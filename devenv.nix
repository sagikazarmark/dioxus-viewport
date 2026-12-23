{
  inputs,
  lib,
  pkgs,
  ...
}:

let
  inherit (pkgs.stdenv) hostPlatform;
  webTools = import inputs.web-tools { inherit (hostPlatform) system; };
  vulkanLib = lib.makeLibraryPath [ pkgs.vulkan-loader ];
in
{
  imports = [ ./demo/_devenv.nix ];

  # wasm-bindgen-test runs the component tests independently of the gallery.
  browsers.firefox.enable = true;

  env = {
    CC_wasm32_unknown_unknown = "${pkgs.llvmPackages.clang-unwrapped}/bin/clang";
  } // lib.optionalAttrs hostPlatform.isLinux {
    # Only the software rendering checks override the host's driver selection.
    VIEWPORT_MESA = "${webTools.mesa}";
  };

  languages.rust = {
    enable = true;
    channel = "stable";
    version = "1.100.1";
    targets = [ "wasm32-unknown-unknown" ];
  };

  packages =
    with pkgs;
    [
      just
      jq
      lld
      cargo-audit
      cargo-deny
      cargo-release
      cargo-watch
      git
      coreutils
      gnugrep
      python313
      actionlint
    ]
    ++ lib.optionals hostPlatform.isLinux [
      webTools.chromium
      webTools.xvfb-run
      vulkan-loader
    ];

  # The isolated renderer tests use system Chromium and the host Vulkan driver.
  enterShell = lib.optionalString hostPlatform.isLinux ''
    export CHROME="''${CHROME:-${webTools.chromium}/bin/chromium}"
    export LD_LIBRARY_PATH="${vulkanLib}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  '';
}
