# Git setup

The repository identity is configured locally using the supplied scripts. Run from the repository root.

PowerShell:

```powershell
.\scripts\configure-git.ps1
git config --local --get user.name
git config --local --get user.email
```

Bash / Zsh:

```sh
sh ./scripts/configure-git.sh
git config --local --get user.name
git config --local --get user.email
```

The values are:

```text
user.name  = gabrielhalsya
user.email = gabrielm1603@gmail.com
```

The scripts use `--local`; they do not alter the global Git identity. They require an existing Git repository (`.git` directory). If you are replacing files in an existing repository, keep that `.git` directory and copy the contents of this project into the repository root.

## Replace files in the existing repository

1. Extract the ZIP.
2. Copy the contents of `desktop-utilities-rust/` into the existing clone's root.
3. Keep the existing `.git` directory; do not run `git init` over it.
4. Run the local identity script above.
5. Generate the dependency lockfile, run checks, and push:

```powershell
cargo generate-lockfile
cargo fmt --all
cargo test --all-targets
cargo build --release
git status
git add -A
git commit -m "Migrate desktop utilities to Rust"
git push
```

If the repository's current branch has no upstream, use `git push -u origin <branch-name>` once. The ZIP does not contain a `.git` directory or a remote URL, so it can be copied into the existing repository without replacing its Git history.
