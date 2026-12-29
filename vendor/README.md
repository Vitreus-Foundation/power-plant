# Vendored crates

Crates from other repositories that we build with our own patches. `patches/` holds every change
we make to upstream code.

```
vendor/
  rustfmt.toml               turns rustfmt off for every copy
  .editorconfig              keeps editors from trimming spaces in patches
  patches/<crate>/
    upstream.toml            where the copy comes from
    0001-….patch             our changes, applied in the order of their numbers
  <crate>/                   the upstream directory with the patches applied
```

## Copies

| Crate | Replaces upstream through | Why a copy |
|---|---|---|
| `pallet-evm-precompile-balances-erc20` | `path` | Moonkit builds against upstream Frontier and we build against our fork, so a git dependency would need a `[patch]` for each Frontier crate it uses, and any change to its code a fork of Moonkit. The copy takes changes as patches and runs its tests in our CI. |
| `pallet-evm-precompileset-assets-erc20` | `path` | Moonkit builds against upstream Frontier and we build against our fork, so a git dependency would need a `[patch]` for each Frontier crate it uses, and any change to its code a fork of Moonkit. The copy takes changes as patches and runs its tests in our CI. |
| `polkadot-node-subsystem-types` | `[patch]` | The node needs a fix in `DefaultSubsystemClient::para_backing_state`, which decodes the answer of a runtime built on stable2407 with the stable2512 layout. |

## What the `[patch]` copies reach

A copy behind `[patch]` replaces the crate for every crate in the graph. This section says which
crates that reaches and why the copy doesn't break them.

### polkadot-node-subsystem-types

Every crate that depends on it, directly or not, builds against the copy, the same on both
networks: our `vitreus-service`, `vitreus-cli` and the node itself, the overseer and the
subsystems, two cumulus crates and `frame-benchmarking-cli`. The direct dependents are
`polkadot-node-core-chain-api`, `polkadot-node-core-runtime-api`, `polkadot-node-subsystem`,
`polkadot-node-subsystem-util`, `polkadot-overseer`, `polkadot-service` and `vitreus-service`.

The adaptation patch changes only the package's keys and lints. Patch 2 changes only
`DefaultSubsystemClient::para_backing_state`, which only prospective-parachains asks for. It also
makes the `RuntimeApiSubsystemClient` impl need `ExecutorProvider<Block>` from the client. Only
`vitreus-service` and `polkadot-service` create a `DefaultSubsystemClient`, both over a full
client, which implements it. The rest of the copy is upstream's code at the commit of our SDK tag.

## Rules

- A copy is the crate's upstream directory, whole and as is, upstream's `Cargo.toml` included.
  The copy's directory and its directory in `patches/` are named after the package.
- Every change to a copy is a patch in `patches/<crate>/`, one topic per patch. The first patch
  adapts the crate to our workspace and stays. Each later patch says in its header why it is
  there and when to drop it, and names its upstream PR, if there is one, as `polkadot-sdk#N`.
- A `.patch` file is exported by `git format-patch`, never edited by hand.
- Change a copy in place, but export each change as a patch in the same PR, or `check` fails.
- A copy from polkadot-sdk stays on the commit of our SDK tag, the one in
  `[workspace.metadata.polkadot-sdk]` of the root `Cargo.toml`. Code from a newer SDK release
  comes as a backport patch, one per upstream PR.
- rustfmt is off for the copies, through `rustfmt.toml` here. Clippy is off through the
  adaptation patch, with `[lints.clippy] all = "allow"` in the copy's `Cargo.toml`.

`upstream.toml` has three keys:

```toml
repository = "<URL of the upstream git repository>"
commit = "<full hash of the upstream commit>"
path = "<the crate's directory in that repository>"
```

## What CI checks

- `vendor.py check`, in the `dependencies` job: every directory here has its
  `patches/<crate>/upstream.toml` and the other way round, and every copy is byte for byte its
  upstream directory at the recorded commit with its patches applied in order.
- `dependencies.py sdk-pin`, in the same job: every copy from polkadot-sdk is on the commit of
  our SDK tag. Otherwise a copy left behind by an SDK bump would keep the old code, and the build
  would pass until the SDK starts to use the crate's new API.
- The copies are workspace members, so `cargo test --workspace` runs their tests.

## Commands

Run from the repository root:

- `python3 .github/scripts/vendor.py check` is the CI check, see "What CI checks".
- `python3 .github/scripts/vendor.py sync <crate>` rebuilds `vendor/<crate>` from its upstream
  and its patches. If a patch doesn't apply, it names the patch and leaves the copy as it is.

`sync` replaces the whole directory, uncommitted changes in it included.

## How to

### Add a copy

1. Write `vendor/patches/<crate>/upstream.toml`. A copy from polkadot-sdk takes the commit of
   our SDK tag.
2. Run `sync <crate>`. With no patches yet, it puts the upstream crate into `vendor/<crate>/`.
   Commit it. The copy is a workspace member at once, and until step 4 cargo fails to load the
   workspace: upstream's `Cargo.toml` takes keys and dependencies from upstream's workspace.
3. Point our graph to the copy. A polkadot-sdk crate gets an entry in
   `[patch."https://github.com/paritytech/polkadot-sdk"]` of the root `Cargo.toml`, any other
   crate a `path` entry in `[workspace.dependencies]`. Add the dependencies that the copy takes
   from `[workspace.dependencies]` and ours lacks, with the source, versions and
   `default-features` of upstream's workspace.
4. Adapt the crate's `Cargo.toml` to our workspace and export the change as patch 1, as in "Add a
   patch". The adaptation patch of an existing copy shows what it takes.
5. In `Cargo.lock`, only the copy's own entry should change. If the SDK moved, the comment on
   `[workspace.metadata.polkadot-sdk]` says how to put it back.
6. Add the copy to "Copies" above, and a copy behind `[patch]` also to "What the `[patch]`
   copies reach".

### Add a patch

1. Change the copy in `vendor/<crate>/` and commit the change on its own: its message becomes the
   patch's header, with a subject, why the change is needed and when to drop it.
2. Export the commit as the next patch:

   ```sh
   git format-patch --relative=vendor/<crate> --zero-commit --no-signature --full-index -N \
       --start-number=<next number> -o vendor/patches/<crate>/ HEAD^
   ```

3. Commit the patch. A PR is squashed on merge, so the commit without its patch never reaches
   `main`.

### Backport an upstream change

1. Apply the change of the upstream commit to the copy, with `path` from `upstream.toml`:

   ```sh
   git -C <checkout of the upstream repository> diff --relative=<path> <commit>^ <commit> \
       | git apply --directory=vendor/<crate>
   ```

2. Commit it with a header as in "Rules" and export it as in "Add a patch".

A backport fits in one crate. A change that needs other SDK crates too needs their copies or an
SDK bump.

### Change a patch

To change patch N:

1. Move patch N and the ones after it out of `vendor/patches/<crate>/`, run `sync <crate>` and
   commit. The copy now has the patches before N.
2. Apply patch N with `git apply --directory=vendor/<crate> <patch>`, make the change and commit
   it with patch N's message.
3. Export the commit with `--start-number=N`. If the subject changed, delete the old file.
4. Move the later patches back, run `sync <crate>` and commit. A later patch that no longer
   applies is written again the same way.

### Move a copy to another commit

1. Write the new commit into `upstream.toml`. For a copy from polkadot-sdk, this is the commit of
   the SDK tag: once `Cargo.lock` is on the new tag,
   `python3 .github/scripts/dependencies.py sdk-pin` prints it.
2. Run `sync <crate>` and commit.
3. If a patch doesn't apply, delete it if it is a backport that the new upstream already has, and
   write any other one again as in "Change a patch".
4. For a copy behind `[patch]`, check its section in "What the `[patch]` copies reach" above.

### Remove a copy

Delete `vendor/<crate>/` and `vendor/patches/<crate>/`, the copy's entry in the root
`Cargo.toml` and its rows above. Remove the entries of `[workspace.dependencies]` that only the
copy used.
