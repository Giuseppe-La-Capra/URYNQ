//! Waiting for interrupts from the programmable logic, as PYNQ's `Interrupt`.
//!
//! An interrupt line goes into the processor directly, where Linux offers it through a UIO device,
//! or through one or more AXI interrupt controllers. [`Interrupt::wait`] blocks until the line is
//! high. Like PYNQ, it does not clear the cause in the IP: do that before waiting again.
//!
//! ```no_run
//! # fn example(overlay: urynq::Overlay) -> urynq::Result<()> {
//! let button = overlay.interrupt("btns_gpio/ip2intc_irpt")?;
//! button.wait()?;
//! # Ok(()) }
//! ```
//!
//! PYNQ waits with asyncio. Here the calling thread blocks instead; several threads can wait on
//! different lines of the same controller at the same time.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use crate::{
    hwh::{InterruptLine, Interrupts},
    Error, Mmio, Overlay, Result,
};

/// Registers of the AXI interrupt controller.
const ISR: usize = 0x04;
const IER: usize = 0x08;
const IAR: usize = 0x0C;
const SIE: usize = 0x10;
const CIE: usize = 0x14;
const MER: usize = 0x1C;

/// The interrupt state of an overlay.
#[derive(Default)]
pub(crate) struct Shared {
    lines: OnceLock<Interrupts>,
    /// Shared with the overlays made by partial reconfiguration, which use the same processor lines.
    trees: Arc<Mutex<Trees>>,
}

impl Shared {
    /// The state for an overlay whose partial region `region` has a new design.
    pub(crate) fn for_partial(&self, region: &str) -> Self {
        let inside = format!("{region}/");
        lock(&self.trees).controllers.retain(|path, _| !path.starts_with(&inside));
        Self { lines: OnceLock::new(), trees: self.trees.clone() }
    }
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("interrupt::Shared")
    }
}

#[derive(Default)]
struct Trees {
    /// By processor interrupt number.
    roots: HashMap<u32, Arc<Tree>>,
    /// Controllers by path: their tree and position in it.
    controllers: HashMap<String, (Arc<Tree>, usize)>,
}

/// One interrupt signal of a design.
pub struct Interrupt {
    tree: Arc<Tree>,
    /// Where the signal arrives: a controller, or the processor line itself.
    node: Node,
    number: u32,
    pin: String,
}

impl std::fmt::Debug for Interrupt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Interrupt").field("pin", &self.pin).finish_non_exhaustive()
    }
}

impl Interrupt {
    /// The interrupt signal at `pin`, such as `buttons/gpio/ip2intc_irpt`.
    pub(crate) fn new(overlay: &Overlay, pin: &str) -> Result<Self> {
        let shared = overlay.interrupts();
        let lines = match shared.lines.get() {
            Some(lines) => lines,
            None => {
                let found = overlay.design().interrupts()?;
                shared.lines.get_or_init(|| found)
            }
        };
        let pin = pin.trim_start_matches('/');
        let line =
            lines.pins.get(pin).ok_or_else(|| Error::NotFound { kind: "interrupt pin", name: pin.into() })?;
        let mut trees = lock(&shared.trees);
        let (tree, node, number) = parent(overlay, lines, &mut trees, line)?;
        Ok(Self { tree, node, number, pin: pin.to_owned() })
    }

    /// The processor line of a simulated overlay, for tests to raise.
    #[cfg(test)]
    pub(crate) fn simulated_line(&self) -> Arc<Simulated> {
        match &self.tree.source {
            Source::Simulated(line) => line.clone(),
            Source::Uio(..) => panic!("not a simulated interrupt"),
        }
    }

    /// The pin, such as `buttons/gpio/ip2intc_irpt`.
    pub fn pin(&self) -> &str {
        &self.pin
    }

    /// Blocks until the signal is high.
    pub fn wait(&self) -> Result<()> {
        self.wait_until(None).map(|_| ())
    }

    /// Like [`Interrupt::wait`], but gives up after `timeout` and returns whether the signal came.
    pub fn wait_timeout(&self, timeout: Duration) -> Result<bool> {
        self.wait_until(Some(Instant::now() + timeout))
    }

    fn wait_until(&self, deadline: Option<Instant>) -> Result<bool> {
        let tree = &*self.tree;
        let mut state = lock(&tree.state);
        let token = state.next_token;
        state.next_token += 1;
        state.add_event(&tree.source, Target::Waiter(token), self.node, self.number)?;
        loop {
            if state.signaled.remove(&token) {
                return Ok(true);
            }
            let left = match deadline.map(|d| d.saturating_duration_since(Instant::now())) {
                Some(left) if left.is_zero() => {
                    // Stays registered, as in PYNQ, but nobody takes the signal any more.
                    state.abandoned.insert(token);
                    return Ok(false);
                }
                left => left,
            };
            if state.reading {
                state = match left {
                    Some(left) => {
                        tree.wake.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0
                    }
                    None => tree.wake.wait(state).unwrap_or_else(PoisonError::into_inner),
                };
                continue;
            }
            // This thread reads the processor line for everyone.
            state.reading = true;
            drop(state);
            let fired = tree.source.wait(left);
            state = lock(&tree.state);
            state.reading = false;
            let fired = fired.inspect_err(|_| tree.wake.notify_all())?;
            if fired {
                for target in std::mem::take(&mut state.root) {
                    state.dispatch(&tree.source, target)?;
                }
            }
            tree.wake.notify_all();
        }
    }
}

/// Finds or makes what a line arrives at, as PYNQ's `_InterruptController.get_parent`.
fn parent(
    overlay: &Overlay,
    lines: &Interrupts,
    trees: &mut Trees,
    line: &InterruptLine,
) -> Result<(Arc<Tree>, Node, u32)> {
    let Some(path) = &line.controller else {
        let irq = line.raw_irq.ok_or_else(|| Error::Hwh("an interrupt line without a number".into()))?;
        let tree = match trees.roots.get(&irq) {
            Some(tree) => tree.clone(),
            None => {
                let source = if overlay.is_simulated() { Source::simulated() } else { Source::uio(irq)? };
                let tree = Arc::new(Tree { source, state: Mutex::default(), wake: Condvar::new() });
                trees.roots.insert(irq, tree.clone());
                tree
            }
        };
        return Ok((tree, Node::Root, 0));
    };
    if let Some((tree, index)) = trees.controllers.get(path) {
        return Ok((tree.clone(), Node::Controller(*index), line.index));
    }
    let own = lines
        .controllers
        .get(path)
        .ok_or_else(|| Error::NotFound { kind: "interrupt controller", name: path.clone() })?;
    let (tree, up, up_number) = parent(overlay, lines, trees, own)?;
    let module = overlay.design().module(path)?;
    let segment = module.segments.first().ok_or_else(|| Error::NotFound {
        kind: "address range of interrupt controller",
        name: path.clone(),
    })?;
    let registers = overlay.map(segment)?.window(0, 32)?;
    registers.write(IER, 0)?;
    let index = {
        let mut state = lock(&tree.state);
        state.controllers.push(Controller {
            registers,
            parent: up,
            number: up_number,
            waiting: Default::default(),
            events: 0,
        });
        state.controllers.len() - 1
    };
    trees.controllers.insert(path.clone(), (tree.clone(), index));
    Ok((tree, Node::Controller(index), line.index))
}

/// Everything behind one processor interrupt line.
struct Tree {
    source: Source,
    state: Mutex<State>,
    wake: Condvar,
}

#[derive(Clone, Copy, Debug)]
enum Node {
    Root,
    Controller(usize),
}

#[derive(Clone, Copy, Debug)]
enum Target {
    Waiter(u64),
    Controller(usize),
}

#[derive(Default)]
struct State {
    /// A thread is reading the processor line.
    reading: bool,
    /// What waits for the processor line.
    root: Vec<Target>,
    controllers: Vec<Controller>,
    signaled: HashSet<u64>,
    abandoned: HashSet<u64>,
    next_token: u64,
}

struct Controller {
    registers: Mmio,
    parent: Node,
    number: u32,
    waiting: [Vec<Target>; 32],
    events: usize,
}

impl State {
    /// PYNQ's `add_event`.
    fn add_event(&mut self, source: &Source, target: Target, node: Node, number: u32) -> Result<()> {
        match node {
            Node::Root => {
                if self.root.is_empty() {
                    source.enable()?;
                }
                self.root.push(target);
            }
            Node::Controller(i) => {
                let bit = (number & 31) as usize;
                let c = &self.controllers[i];
                if c.waiting[bit].is_empty() {
                    c.registers.write(SIE, 1 << bit)?;
                }
                if c.events == 0 {
                    let (parent, up) = (c.parent, c.number);
                    self.add_event(source, Target::Controller(i), parent, up)?;
                }
                let c = &mut self.controllers[i];
                c.waiting[bit].push(target);
                c.events += 1;
                c.registers.write(MER, 3)?;
            }
        }
        Ok(())
    }

    fn dispatch(&mut self, source: &Source, target: Target) -> Result<()> {
        match target {
            Target::Waiter(token) => {
                if !self.abandoned.remove(&token) {
                    self.signaled.insert(token);
                }
            }
            Target::Controller(i) => self.set(source, i)?,
        }
        Ok(())
    }

    /// PYNQ's `_InterruptController.set`.
    fn set(&mut self, source: &Source, i: usize) -> Result<()> {
        let registers = self.controllers[i].registers.clone();
        let irqs = registers.read(ISR)?;
        for bit in (0..32).filter(|bit| irqs & 1 << bit != 0) {
            registers.write(CIE, 1 << bit)?;
            let waiting = std::mem::take(&mut self.controllers[i].waiting[bit]);
            self.controllers[i].events -= waiting.len();
            for target in waiting {
                self.dispatch(source, target)?;
            }
        }
        registers.write(IAR, irqs)?;
        let c = &self.controllers[i];
        if c.events > 0 {
            let (parent, up) = (c.parent, c.number);
            self.add_event(source, Target::Controller(i), parent, up)?;
        }
        Ok(())
    }
}

/// A processor interrupt line.
enum Source {
    Uio(File, PathBuf),
    Simulated(Arc<Simulated>),
}

/// A line that tests raise by hand.
#[derive(Default)]
pub(crate) struct Simulated {
    raised: Mutex<u32>,
    wake: Condvar,
}

impl Simulated {
    #[cfg(test)]
    pub(crate) fn raise(&self) {
        *lock(&self.raised) += 1;
        self.wake.notify_all();
    }
}

impl Source {
    fn simulated() -> Self {
        Source::Simulated(Arc::default())
    }

    fn uio(irq: u32) -> Result<Self> {
        let path = uio_for_irq(Path::new("/"), irq)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|source| Error::File { path: path.clone(), source })?;
        Ok(Source::Uio(file, path))
    }

    /// Unmasks the line, as PYNQ's `UioController.add_event`.
    fn enable(&self) -> Result<()> {
        match self {
            Source::Uio(file, path) => (&*file)
                .write_all(&[0, 0, 0, 1])
                .map_err(|source| Error::Write { path: path.clone(), source }),
            Source::Simulated(_) => Ok(()),
        }
    }

    /// Waits for the line, and returns whether it fired before the timeout.
    fn wait(&self, timeout: Option<Duration>) -> Result<bool> {
        match self {
            Source::Uio(file, path) => {
                let fail = |source| Error::File { path: path.clone(), source };
                if let Some(timeout) = timeout {
                    let mut poll = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                    let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
                    // SAFETY: one valid pollfd.
                    match unsafe { libc::poll(&mut poll, 1, ms) } {
                        0 => return Ok(false),
                        n if n < 0 => return Err(fail(std::io::Error::last_os_error())),
                        _ => {}
                    }
                }
                let mut count = [0; 4];
                (&*file).read_exact(&mut count).map_err(fail)?;
                Ok(true)
            }
            Source::Simulated(line) => {
                let mut raised = lock(&line.raised);
                let deadline = timeout.map(|t| Instant::now() + t);
                while *raised == 0 {
                    let left = deadline.map(|d| d.saturating_duration_since(Instant::now()));
                    raised = match left {
                        Some(left) if left.is_zero() => return Ok(false),
                        Some(left) => {
                            line.wake.wait_timeout(raised, left).unwrap_or_else(PoisonError::into_inner).0
                        }
                        None => line.wake.wait(raised).unwrap_or_else(PoisonError::into_inner),
                    };
                }
                *raised -= 1;
                Ok(true)
            }
        }
    }
}

/// The UIO device of a processor interrupt, as PYNQ's `get_uio_irq` and `get_uio_device`.
fn uio_for_irq(root: &Path, irq: u32) -> Result<PathBuf> {
    let path = root.join("proc/interrupts");
    let text = fs::read_to_string(&path).map_err(|source| Error::File { path, source })?;
    let name = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .rfind(|cols| cols.len() >= 7 && cols[cols.len() - 3] == irq.to_string())
        .map(|cols| cols[cols.len() - 1].to_owned());
    let not_found = || Error::NotFound { kind: "UIO device for interrupt", name: irq.to_string() };
    let name = name.ok_or_else(not_found)?;
    let class = root.join("sys/class/uio");
    let devices = fs::read_dir(&class).map_err(|source| Error::File { path: class.clone(), source })?;
    for dev in devices.filter_map(|d| d.ok()) {
        let found = fs::read_to_string(dev.path().join("name")).unwrap_or_default();
        if found.trim() == name {
            return Ok(root.join("dev").join(dev.file_name()));
        }
    }
    Err(not_found())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Design;

    fn overlay() -> Overlay {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/wiring.hwh");
        Overlay::simulated(Design::from_file(path).unwrap())
    }

    fn line(overlay: &Overlay, irq: u32) -> Arc<Simulated> {
        let trees = lock(&overlay.interrupts().trees);
        match &trees.roots[&irq].source {
            Source::Simulated(line) => line.clone(),
            Source::Uio(..) => unreachable!(),
        }
    }

    #[test]
    fn through_a_controller() {
        let overlay = overlay();
        let sw = overlay.interrupt("sw/ip2intc_irpt").unwrap();
        let gpio = overlay.interrupt("gpio/ip2intc_irpt").unwrap();
        assert!(!sw.wait_timeout(Duration::from_millis(10)).unwrap());
        let intc = overlay.map(&overlay.design().module("intc").unwrap().segments[0]).unwrap();
        // The switches are input 1 of the controller, which is input 0 of the processor.
        assert_eq!(intc.read(SIE).unwrap(), 1 << 1);
        assert_eq!(intc.read(MER).unwrap(), 3);

        let waiter = std::thread::spawn(move || sw.wait().unwrap());
        std::thread::sleep(Duration::from_millis(20));
        intc.write(ISR, 1 << 1).unwrap();
        line(&overlay, 121).raise();
        waiter.join().unwrap();
        assert_eq!((intc.read(CIE).unwrap(), intc.read(IAR).unwrap()), (1 << 1, 1 << 1));

        // A line straight into the processor.
        line(&overlay, 122).raise();
        assert!(gpio.wait_timeout(Duration::from_secs(1)).unwrap());
        assert!(overlay.interrupt("nothing/irq").is_err());
    }

    #[test]
    fn finds_the_uio_device() {
        let root = std::env::temp_dir().join(format!("urynq-{}-uio", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("proc")).unwrap();
        fs::create_dir_all(root.join("sys/class/uio/uio3")).unwrap();
        fs::write(root.join("sys/class/uio/uio3/name"), "fabric\n").unwrap();
        let interrupts = " 49:  0  0  0  0  GICv2 121 Level  fabric\n 50: 0 0 0 0 GICv2 122 Level other\n";
        fs::write(root.join("proc/interrupts"), interrupts).unwrap();
        assert_eq!(uio_for_irq(&root, 121).unwrap(), root.join("dev/uio3"));
        assert!(uio_for_irq(&root, 122).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
