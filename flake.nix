{
  description = "Flake for BalatroTUI";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  inputs.flake-utils.url = "github:numtide/flake-utils";

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      ...
    }:

    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs { inherit system; };
        manifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      in
      {
        packages.default = pkgs.rustPlatform.buildRustPackage {
          pname = "balatro_tui";
          version = manifest.workspace.package.version;

          src = self;

          cargoLock.lockFile = ./Cargo.lock;

          meta = {
            description = "A TUI clone of Balatro, a game by LocalThunk";
            homepage = "https://github.com/Passeriform/BalatroTUI";
            license = pkgs.lib.licenses.gpl3Only;
            maintainers = with pkgs.lib.maintainers; [ ];
            mainProgram = "balatro_tui";
          };
        };
      }
    );
}
