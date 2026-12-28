{ pkgs ? import <nixpkgs> { } }:
let
  rust = pkgs.rust_1_100.packages.stable or pkgs;
  linux = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux;
  desktop = with pkgs; linux [
    alsa-lib
    fontconfig
    freetype
    libxcb
    libxkbcommon
    vulkan-loader
    wayland
    stdenv.cc.cc.lib
  ];
in
pkgs.mkShell {
  packages = with pkgs; [
    rust.cargo
    rust.rustc
    rust.rustfmt
    rust.clippy
    pkg-config
    curl
    ffmpeg
    mpv
  ];
  buildInputs = desktop;
  shellHook = ''
    export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath desktop}:$LD_LIBRARY_PATH"
    if [ -z "$BUNGEE_LIBRARY" ]; then
      BUNGEE_LIBRARY="$(./scripts/bungee)" && export BUNGEE_LIBRARY
    fi
  '';
}
