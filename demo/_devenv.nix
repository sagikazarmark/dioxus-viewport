{
  config,
  pkgs,
  ...
}:

let
  cwd = "${config.git.root}/demo";
  servePort = config.processes."demo:serve".ports.http.value;
  workerPort = config.processes."demo:worker".ports.http.value;
in
{
  env = {
    PLAYWRIGHT_BASE_URL = "http://127.0.0.1:${toString servePort}";
    DEMO_WORKER_URL = "http://127.0.0.1:${toString workerPort}";
    CF_SEND_TELEMETRY = "false";
    WRANGLER_SEND_METRICS = "false";
  };

  browsers.playwright = {
    enable = true;
    packageLock = ./package-lock.json;
    browsers = [
      "chromium"
      "chromium-headless-shell"
      "ffmpeg"
    ];
  };

  dioxus = {
    enable = true;
    cargoLock = ./Cargo.lock;
  };

  languages.javascript = {
    enable = true;
    package = pkgs.nodejs_24;
    npm.enable = true;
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
}
