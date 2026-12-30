"""Generates the Rust bindings of the RF data converter driver from xrfdc.h and PYNQ's lists.

Run from crates/urynq, then format:

    python3 rfdc/generate.py rfdc/src/xrfdc.h src/rfdc/generated.rs rfdc/sizes.h
    cargo fmt

The lists of properties and functions below are those of PYNQ 4.1.0's xrfdc/__init__.py.
"""
import re, sys
H = open(sys.argv[1]).read()
OUT = sys.argv[2]
SIZES = sys.argv[3]

def camel(name):
    n = _camel(name)
    return 'ty' if n == 'type' else n

def _camel(name):
    return re.sub(r'(?<!^)(?=[A-Z][a-z])|(?<=[a-z0-9])(?=[A-Z])', '_', name).lower().replace('__', '_')

# ---- structs -------------------------------------------------------------------------------------
PRIM = {'u8': 'u8', 'u16': 'u16', 'u32': 'u32', 'u64': 'u64', 's32': 'i32', 's16': 'i16', 'int': 'c_int',
        'double': 'f64', 'float': 'f32', 'metal_phys_addr_t': 'c_ulong'}
structs = {}
for body, name in re.findall(r'typedef struct \{(.*?)\}\s*(XRFdc_\w+);', H, re.S):
    fields = []
    body = re.sub(r'/\*.*?\*/', '', body, flags=re.S)
    body = re.sub(r'#ifndef SDT\s*(.*?)#else.*?#endif', r'\1', body, flags=re.S)
    for line in body.split(';'):
        line = line.strip()
        if not line:
            continue
        m = re.match(r'(?:struct\s+)?(\w+)\s*(\*?)\s*(\w+)((?:\[\d+\])*)$', line)
        assert m, (name, line)
        ty, ptr, fname, dims = m.groups()
        fields.append((ty, ptr, fname, [int(d) for d in re.findall(r'\d+', dims)]))
    structs[name] = fields

def rname(c):
    return c.replace('XRFdc_', '').replace('_', '')

def rtype(ty, ptr, dims=()):
    t = '*mut c_void' if ptr else (PRIM.get(ty) or rname(ty))
    for d in reversed(dims):
        t = f'[{t}; {d}]'
    return t

PUBLIC = []  # in order of first use
def need(c):
    if c in PUBLIC or c not in structs:
        return
    for ty, ptr, _, _ in structs[c]:
        if not ptr:
            need(ty)
    PUBLIC.append(c)

# ---- functions -----------------------------------------------------------------------------------
protos = {}
for ret, name, args in re.findall(r'(u32|u16|u8|s32|int|double|void|float)\s+XRFdc_(\w+)\(([^)]*)\);', H.replace('\n', ' ')):
    params = []
    for a in args.split(','):
        a = ' '.join(a.split())
        m = re.match(r'(?:const\s+)?(\w+)\s*(\*?)\s*(\w+)$', a)
        if m:
            params.append(m.groups())
    protos[name] = (ret, params)

CONTEXT = {'Type': 'ty', 'Tile_Id': 'tile', 'Tile': 'tile', 'Block_Id': 'block'}
externs = {}
missing = []

def emit(name, level, kind, rust=None, check=True):
    """kind: 'get', 'set' or 'call'."""
    if name not in protos:
        missing.append(f'{level}: {name}')
        return ''
    ret, params = protos[name]
    externs[name] = (ret, params)
    have = {'rfdc': set(), 'tile': {'ty', 'tile'}, 'block': {'ty', 'tile', 'block'}}[level]
    args_in, call, outs, decl = [], ['inst'], [], []
    for ty, ptr, pname in params[1:]:
        ctx = CONTEXT.get(pname)
        if ctx and not ptr and ctx in have:
            call.append(f'self.{ctx} as _' if ctx != 'ty' else 'self.ty as u32')
            continue
        is_struct = ty in structs
        if is_struct:
            need(ty)
        rt = rtype(ty, False)
        out = ptr and (kind == 'get' or (kind == 'call' and (not is_struct or name.startswith('Get'))))
        if out:
            v = f'out{len(outs)}'
            outs.append((v, rt))
            call.append(f'&mut {v}')
        elif ptr:
            arg = camel(pname.replace('Ptr', '')) or 'value'
            args_in.append(f'{arg}: &mut {rt}')
            call.append(arg)
        else:
            arg = camel(pname)
            args_in.append(f'{arg}: {rt}')
            call.append(arg)
    rret = 'Self' if False else (PRIM.get(ret) or '()')
    method = rust or camel(name)
    R = 'self' if level == 'rfdc' else 'self.rfdc'
    if ret == 'void':
        check = False
    sig = ', '.join(['&self'] + args_in)
    lines = [f'    /// `XRFdc_{name}`.']
    if not check:
        lines.append(f'    pub fn {method}({sig}) -> {rret if ret != "void" else "()"} {{')
        for v, t in outs:
            lines.append(f'        let mut {v} = <{t}>::default();')
        lines.append(f'        {R}.with(|inst| unsafe {{ ffi::XRFdc_{name}({", ".join(call)}) }})')
        lines.append('    }')
        return '\n'.join(lines) + '\n\n'
    result = '()' if not outs else outs[0][1] if len(outs) == 1 else '(' + ', '.join(t for _, t in outs) + ')'
    lines.append(f'    pub fn {method}({sig}) -> Result<{result}> {{')
    for v, t in outs:
        lines.append(f'        let mut {v} = <{t}>::default();')
    lines.append(f'        let status = {R}.with(|inst| unsafe {{ ffi::XRFdc_{name}({", ".join(call)}) }});')
    lines.append(f'        {R}.check("{name}", status)?;')
    value = '()' if not outs else outs[0][0] if len(outs) == 1 else '(' + ', '.join(v for v, _ in outs) + ')'
    lines.append(f'        Ok({value})')
    lines.append('    }')
    return '\n'.join(lines) + '\n\n'

def props(level, table):
    s = ''
    for name, ro in table:
        s += emit(f'Get{name}', level, 'get', camel(name))
        if not ro:
            s += emit(f'Set{name}', level, 'set', 'set_' + camel(name))
    return s

def methods(level, table):
    return ''.join(emit(n, level, 'call', check=c) for n, c in table)

block_props = [('BlockStatus', 1), ('MixerSettings', 0), ('QMCSettings', 0), ('CoarseDelaySettings', 0),
               ('NyquistZone', 0), ('EnabledInterrupts', 1), ('PwrMode', 0), ('Coupling', 1)]
adc_props = [('DecimationFactor', 0), ('CalibrationMode', 0), ('FabRdVldWords', 0), ('FabWrVldWords', 1),
             ('DecimationFactorObs', 0), ('FabRdVldWordsObs', 0), ('FabWrVldWordsObs', 1), ('Dither', 0),
             ('CalFreeze', 0), ('DSA', 0), ('SignalDetector', 0), ('LinkCoupling', 1),
             ('ThresholdSettings', 0)]
dac_props = [('InterpolationFactor', 0), ('DecoderMode', 0), ('OutputCurr', 1), ('InvSincFIR', 0),
             ('FabRdVldWords', 1), ('FabWrVldWords', 0), ('DataPathMode', 0), ('IMRPassMode', 0),
             ('DACCompMode', 0), ('DACDataScaler', 0)]
tile_props = [('FabClkOutDiv', 0), ('FIFOStatus', 1), ('ClockSource', 1), ('PLLLockStatus', 1),
              ('PLLConfig', 1), ('MTSEnable', 1), ('MaxSampleRate', 1), ('MinSampleRate', 1)]
rfdc_props = [('IPStatus', 1), ('ClkDistribution', 1)]
block_methods = [('ResetNCOPhase', 1), ('UpdateEvent', 1), ('ResetInternalFIFOWidth', 1),
                 ('GetConnectedIData', 0), ('GetConnectedQData', 0), ('GetConnectedIQData', 1),
                 ('SetConnectedIQData', 0), ('GetDataType', 0), ('GetDataWidth', 0), ('IsFifoEnabled', 0),
                 ('CheckBlockEnabled', 0), ('CheckDigitalPathEnabled', 0), ('Get_BlockBaseAddr', 0)]
dac_block_methods = [('SetDACVOP', 1), ('IsDACBlockEnabled', 0), ('IsDACDigitalPathEnabled', 0),
                     ('GetInverseSincFilter', 0), ('GetMixedMode', 0)]
adc_block_methods = [('DisableCoefficientsOverride', 1), ('ResetInternalFIFOWidthObs', 1),
                     ('SetCalCoefficients', 1), ('GetCalCoefficients', 1), ('IsADCBlockEnabled', 0),
                     ('IsADCDigitalPathEnabled', 0)]
tile_methods = [('StartUp', 1), ('Shutdown', 1), ('Reset', 1), ('CustomStartUp', 1), ('WaitForState', 1),
                ('SetupFIFO', 1), ('DumpRegs', 1), ('DynamicPLLConfig', 1), ('MultiBand', 1),
                ('GetFabClkFreq', 0), ('GetMultibandConfig', 0), ('CheckTileEnabled', 0),
                ('Get_TileBaseAddr', 0)]
adc_tile_methods = [('SetupFIFOObs', 1), ('SetupFIFOBoth', 1), ('GetFIFOStatusObs', 1),
                    ('GetNoOfADCBlocks', 0), ('IsHighSpeedADC', 0)]
dac_tile_methods = [('GetNoOfDACBlock', 0)]
rfdc_methods = [('SetClkDistribution', 1), ('GetTileLayout', 0), ('Get_IPBaseAddr', 0),
                ('GetMasterTile', 0), ('GetSysRefSource', 0), ('RDReg', 0), ('ClrSetReg', 1), ('ClrReg', 1),
                ('MultiConverter_Sync', 1), ('MTS_Sysref_Config', 1)]

impls = {
    'AdcBlock': props('block', block_props) + props('block', adc_props) + methods('block', block_methods)
                + methods('block', adc_block_methods),
    'DacBlock': props('block', block_props) + props('block', dac_props) + methods('block', block_methods)
                + methods('block', dac_block_methods),
    'AdcTile': props('tile', tile_props) + methods('tile', tile_methods) + methods('tile', adc_tile_methods),
    'DacTile': props('tile', tile_props) + methods('tile', tile_methods) + methods('tile', dac_tile_methods),
    'Rfdc': props('rfdc', rfdc_props) + methods('rfdc', rfdc_methods),
}
for extra in ['XRFdc_Config', 'XRFdc_MultiConverter_Sync_Config', 'XRFdc_Threshold_Settings']:
    need(extra)

o = ['// Generated from xrfdc.h (embeddedsw xilinx_v2025.2) and the lists in PYNQ\'s xrfdc/__init__.py.',
     '// The names are those of the C driver. Do not edit by hand.', '',
     '#![allow(non_snake_case, missing_docs, clippy::too_many_arguments, clippy::unnecessary_cast, clippy::unused_unit)]', '',
     '#[allow(unused_imports)]\nuse std::ffi::{c_int, c_ulong, c_void};', '',
     'use super::{AdcBlock, AdcTile, DacBlock, DacTile, Rfdc};', 'use crate::Result;', '']
for c in PUBLIC:
    vis = 'pub(crate)' if c == 'XRFdc_Config' else 'pub'
    o.append(f'/// `{c}`.')
    o.append('#[repr(C)]')
    o.append('#[derive(Clone, Copy, Debug, Default)]' if not any(p for _, p, _, _ in structs[c]) else '#[derive(Clone, Copy, Debug)]')
    o.append(f'{vis} struct {rname(c)} {{')
    for ty, ptr, f, dims in structs[c]:
        o.append(f'    pub {f}: {rtype(ty, ptr, dims)},')
    o.append('}')
    o.append('')
o.append('/// Sizes of the structures above, in order, to compare with the C compiler\'s.')
o.append('pub(crate) const SIZES: [usize; %d] = [' % len(PUBLIC))
for c in PUBLIC:
    o.append(f'    std::mem::size_of::<{rname(c)}>(),')
o.append('];')
o.append('')
o.append('pub(crate) mod ffi {')
o.append('    use super::*;')
o.append('    use crate::rfdc::Instance;')
o.append('    extern "C" {')
for name, (ret, params) in externs.items():
    ps = ['inst: *mut Instance']
    for ty, ptr, pname in params[1:]:
        t = rtype(ty, False)
        ps.append(f'{pname}: {"*mut " if ptr else ""}{t}')
    r = '' if ret == 'void' else f' -> {PRIM[ret]}'
    o.append(f'        pub fn XRFdc_{name}({", ".join(ps)}){r};')
o.append('    }')
o.append('}')
o.append('')
for t, body in impls.items():
    o.append(f'impl {t}<\'_> {{' if t != 'Rfdc' else 'impl Rfdc {')
    o.append(body.rstrip('\n'))
    o.append('}')
    o.append('')
text = '\n'.join(o)
# Hidden in PYNQ too: used through `Threshold`.
for m in ['threshold_settings', 'set_threshold_settings']:
    text = text.replace(f'    pub fn {m}(', f'    pub(super) fn {m}(')
open(OUT, 'w').write(text)
open(SIZES, 'w').write(
    '/* Generated with generated.rs: the structures that Rust mirrors, in its order. */\n'
    + '#define URYNQ_RFDC_STRUCTS ' + ', '.join(f'sizeof({c})' for c in PUBLIC) + '\n')
print('missing:', missing, file=sys.stderr)
