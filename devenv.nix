{
  config,
  inputs,
  lib,
  pkgs,
  ...
}:

let
  cwd = "${config.git.root}/demo";
  servePort = config.processes."demo:serve".ports.http.value;
  workerPort = config.processes."demo:worker".ports.http.value;

  inherit (pkgs.stdenv) hostPlatform;
  webTools = import inputs.web-tools { inherit (hostPlatform) system; };
  vulkanLib = lib.makeLibraryPath [ pkgs.vulkan-loader ];
in
{
  cachix.pull = [ "sagikazarmark-ci" ];

  env = {
    CC_wasm32_unknown_unknown = "${pkgs.llvmPackages.clang-unwrapped}/bin/clang";

    PLAYWRIGHT_BASE_URL = "http://127.0.0.1:${toString servePort}";
    DEMO_WORKER_URL = "http://127.0.0.1:${toString workerPort}";
    CF_SEND_TELEMETRY = "false";
    WRANGLER_SEND_METRICS = "false";
    WEBKIT_EGL_VENDOR = if pkgs.stdenv.isLinux then
      "${pkgs.mesa}/share/glvnd/egl_vendor.d/50_mesa.json" else "";
  } // lib.optionalAttrs hostPlatform.isLinux {
    # Only the software rendering checks override the host's driver selection.
    VIEWPORT_MESA = "${webTools.mesa}";
    VIEWPORT_WEBGL_CHROME = "${webTools.chromium}/bin/chromium";
  };

  packages =
    with pkgs;
    [
      just
      jq
      lld
      cargo-audit
      cargo-deny
      cargo-fuzz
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

  browsers = {
    # wasm-bindgen-test runs the component tests independently of the gallery.
    firefox.enable = true;

    lightpanda = {
      enable = true;
      serve.enable = true;
      serve.protocols = [ "cdp" ];
    };

    playwright = {
      enable = true;
      packageLock = ./demo/package-lock.json;
      browsers = [
        "chromium"
        "chromium-headless-shell"
        "firefox"
        "webkit"
        "ffmpeg"
      ];
    };
  };

  languages.rust = {
    enable = true;
    channel = "stable";
    version = "1.100.1";
    targets = [ "wasm32-unknown-unknown" ];
  };

  languages.javascript = {
    enable = true;
    package = pkgs.nodejs_24;
    npm.enable = true;
  };

  dioxus = {
    enable = true;
    cargoLock = ./demo/Cargo.lock;
  };

  tasks."demo:assets" = {
    inherit cwd;
    description = "Build the demo's stylesheet";
    exec = "just build-assets";
  };

  processes = {
    "demo:assets" = {
      inherit cwd;
      after = [ "demo:assets" ];
      exec = "just watch-assets";
    };

    "demo:serve" = {
      inherit cwd;
      after = [ "devenv:processes:demo:assets@started" ];
      ports.http.allocate = 8080;
      exec = "just serve --port ${toString servePort}";
    };

    # Serve exactly the bundle built locally or downloaded by CI.
    "demo:worker" = {
      inherit cwd;
      start.enable = false;
      ports.http.allocate = 8787;
      exec = "just worker --port ${toString workerPort}";
      ready = {
        http.get.port = workerPort;
        period = 1;
        failure_threshold = 60;
      };
    };
  };

  # Native renderer tests use the host Vulkan driver.
  enterShell = lib.optionalString hostPlatform.isLinux ''
    export LD_LIBRARY_PATH="${vulkanLib}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  '';

  outputs.demo = import ./demo/default.nix { inherit config pkgs; };
}
