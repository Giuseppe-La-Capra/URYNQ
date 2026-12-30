#!/bin/sh
# Builds the guide and the API documentation, and publishes them to GitHub Pages by pushing them to the
# gh-pages branch of the remote (default: origin).
#
#   docs/publish.sh            build and publish
#   docs/publish.sh --build    only build, into docs/book
#
# .github/workflows/docs.yml runs it on every change to master that affects the site.
#
# Needs mdbook, cargo, and clang for the API documentation of the rfdc and hdmi features (without clang,
# they are left out).
set -eu

docs=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$docs")
remote=${REMOTE:-origin}

cd "$docs"
rm -rf book
mdbook build

features=""
if command -v "${URYNQ_CLANG:-clang}" >/dev/null 2>&1; then
    features="--features rfdc,hdmi"
fi
(cd "$root/crates/urynq" && cargo doc --no-deps $features)
cp -R "$root/target/doc" book/api
# The API documentation points to the favicon by this name; mdBook only keeps a renamed copy.
cp theme/favicon.svg book/favicon.svg
# GitHub Pages must not run Jekyll, which would drop rustdoc's folders that start with an underscore.
touch book/.nojekyll

[ "${1:-}" = "--build" ] && { echo "Built $docs/book"; exit 0; }

# The branch holds only the site, one commit each time, so it does not grow with every publish.
source=$(git -C "$root" rev-parse --short HEAD)
# PUBLISH_URL overrides where to push, for the workflow that publishes with its own token.
url=${PUBLISH_URL:-$(git -C "$root" remote get-url "$remote")}
cd book
rm -rf .git
git init -q
git checkout -q -b gh-pages
git add -A
git -c user.name="$(git -C "$root" config user.name || echo URYNQ)" \
    -c user.email="$(git -C "$root" config user.email || echo urynq@users.noreply.github.com)" \
    commit -q -m "Documentation of $source"
git push -q -f "$url" gh-pages
rm -rf .git
# Not the URL itself: in the workflow it holds a token.
echo "Published the documentation of $source to the gh-pages branch${PUBLISH_URL:+ of PUBLISH_URL}${PUBLISH_URL:- of $remote}."
