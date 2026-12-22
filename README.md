# NixOS Config
### Everything. 
Dotfiles, configs, packages. 
All in single repo.
Thanks to Nix.

## Checks

Run `nix develop --command just ci` for the same formatting, lint, test,
and Wawa evaluation steps as GitHub Actions. Inside `nix develop`, use
`just test-python`, `just test-panels`, or `just test-launcher` for one suite.
These checks do not switch the running system.
