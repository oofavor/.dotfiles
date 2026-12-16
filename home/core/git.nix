{ config, ... }:
let
  signingKey = ./ssh/id_ed25519.pub;
  email = "favorxog@gmail.com";
in
{
  # Basic configuration of git
  programs.git = {
    enable = true;
    settings = {
      user.name = "oofavor";
      user.email = email;

      init.defaultBranch = "main";
      pull.rebase = true;
      push.autoSetupRemote = true;
      rebase.autoStash = true;
      rerere.enabled = true;
      merge.conflictStyle = "zdiff3";
      diff.algorithm = "histogram";
      fetch.prune = true;
      # Lets `git log --show-signature` verify our own SSH-signed commits.
      gpg.ssh.allowedSignersFile = "${config.home.homeDirectory}/.ssh/allowed_signers";
    };
    # Sign commits and tags with the SSH key (through the agent). For GitHub's
    # "Verified" badge, add it once: gh ssh-key add ~/.ssh/id_ed25519.pub --type signing
    signing = {
      format = "ssh";
      key = "${config.home.homeDirectory}/.ssh/id_ed25519.pub";
      signByDefault = true;
    };
    ignores = [
      ".direnv/"
      "result"
      "result-*"
      "**/.claude/settings.local.json"
    ];
  };

  home.file.".ssh/allowed_signers".text =
    "${email} namespaces=\"git\" ${builtins.readFile signingKey}";

  programs.delta = {
    enable = true;
    enableGitIntegration = true;
    options = {
      navigate = true;
      side-by-side = true;
    };
  };

  # Github cli
  programs.gh = {
    enable = true;
    gitCredentialHelper = {
      enable = true;
    };
  };
}
