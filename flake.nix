{
  description = "Development shell";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    nixpkgs-llvm18.url = "github:NixOS/nixpkgs/nixos-25.05";
  };

  outputs = { nixpkgs, nixpkgs-llvm18, ... }:
  let
    systems = [ "x86_64-linux" "aarch64-linux" ];

      shellFor =
        system:
        let
          pkgs = import nixpkgs { inherit system; };
          llvm18 = nixpkgs-llvm18.legacyPackages.${system}.llvmPackages_18;
        in
        # Rust and Bun are installed outside Nix.
        pkgs.mkShellNoCC {
          packages = [
            pkgs.just

            # WebAssembly
            pkgs.wasm-pack
            pkgs.wasm-bindgen-cli
            pkgs.binaryen

            # LLVM 18
            llvm18.llvm
            llvm18.lld

            # Test oracles
            pkgs.qemu-user
          ];
        };
    in
    {
      devShells = nixpkgs.lib.genAttrs systems
        (system: { default = shellFor system; });
    };
}
