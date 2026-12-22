{
  description = "I like descriptive descriptions";

  nixConfig = {
    extra-substituters = [
      "https://nix-community.cachix.org"
      "https://rex-rune.cachix.org"
    ];
    extra-trusted-public-keys = [
      "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
      "rex-rune.cachix.org-1:a4YAUumUdnqntmKL5x1x7tg5v6JQ7Th2S8oBIZlO71E="
    ];
  };

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

    dasi-launcher = {
      url = "path:./flakes/dasi-launcher";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    nixos-hardware.url = "github:NixOS/nixos-hardware";

    ardia = {
      url = "github:ardia-browser/ardia";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    zen-browser = {
      url = "github:0xc000022070/zen-browser-flake";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    stylix = {
      url = "github:danth/stylix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    minimal-tmux = {
      url = "github:niksingh710/minimal-tmux-status";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    niri = {
      url = "github:sodiboo/niri-flake";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    antigravity-nix = {
      url = "github:jacopone/antigravity-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    claude-code = {
      url = "github:sadjow/claude-code-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    codex = {
      url = "github:sadjow/codex-cli-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    nix-index-database = {
      url = "github:nix-community/nix-index-database";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    sops-nix = {
      url = "github:Mic92/sops-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Prebuilt release binary; `nix flake update rex` moves to the newest snapshot.
    rex.url = "https://pkgs.superlogical.com/rex/nix/snapshot.tar.gz";

    # Keeps its own nixpkgs/zig pins so Cachix binary cache hits match upstream.
    rex-rune.url = "github:shuv1337/rex-rune";

    strata = {
      url = "github:lgse/strata";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      nixpkgs,
      home-manager,
      stylix,
      niri,
      nixos-hardware,
      nix-index-database,
      sops-nix,
      ...
    }@inputs:
    let
      mkHost =
        {
          hostname,
          username ? "ofavor",
          system ? "x86_64-linux",
          extraModules ? [ ],
        }:
        nixpkgs.lib.nixosSystem {
          inherit system;
          specialArgs = {
            inherit inputs username;
          };
          modules = [
            stylix.nixosModules.stylix
            niri.nixosModules.niri
            sops-nix.nixosModules.sops
            ./hosts/${hostname}/configuration.nix
            home-manager.nixosModules.home-manager
            {
              home-manager.useGlobalPkgs = true;
              home-manager.useUserPackages = true;
              # A file an app already wrote is moved aside instead of failing the switch.
              home-manager.backupFileExtension = "hm-bak";
              home-manager.sharedModules = [
                nix-index-database.homeModules.nix-index
                sops-nix.homeManagerModules.sops
              ];
              home-manager.users.${username} = import ./hosts/${hostname}/home.nix;
              home-manager.extraSpecialArgs = {
                inherit inputs username;
              };
            }
          ]
          ++ extraModules;
        };
    in
    {
      formatter.x86_64-linux = nixpkgs.legacyPackages.x86_64-linux.nixfmt-tree;

      devShells.x86_64-linux =
        let
          pkgs = nixpkgs.legacyPackages.x86_64-linux;
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              just
              nodejs
              statix
              deadnix
              ruff
              nixfmt
              python3
            ];
          };
        };

      nixosConfigurations = {
        # Xiaomi Redmi Book Pro 14 2022
        wawa = mkHost {
          hostname = "wawa";
          extraModules = [
            nixos-hardware.nixosModules.common-cpu-amd
            nixos-hardware.nixosModules.common-pc-laptop
            nixos-hardware.nixosModules.common-pc-laptop-ssd
          ];
        };
      };
    };
}
