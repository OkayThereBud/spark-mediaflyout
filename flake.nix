{
  description = "Spark Media Flyout: shows and controls what is playing";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      each = f: nixpkgs.lib.genAttrs systems (s: f nixpkgs.legacyPackages.${s});
    in
    {
      packages = each (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "spark-mediaflyout";
          version = (fromTOML (builtins.readFile ./Cargo.toml)).package.version;
          src = self;
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [ pkgs.autoPatchelfHook ];
          buildInputs = [ pkgs.stdenv.cc.cc.lib ];
          # Nixpkgs asks for a system copy of the TLS library, which it does not have.
          preBuild = "unset AWS_LC_SYS_USE_SYSTEM";
          # Opened while the program runs.
          runtimeDependencies = with pkgs; [
            libxkbcommon wayland vulkan-loader libGL
            libx11 libxcb libxcursor libxi
          ];
          postInstall = ''
            install -Dm644 packaging/linux/app.spark.MediaFlyout.desktop -t $out/share/applications
            install -Dm644 packaging/linux/app.spark.MediaFlyout.png -t $out/share/icons/hicolor/256x256/apps
            install -Dm644 LICENSE assets/fonts/licenses/* -t $out/share/licenses/spark-mediaflyout
          '';
          meta = {
            mainProgram = "spark-mediaflyout";
            homepage = "https://github.com/OkayThereBud/spark-mediaflyout";
            license = pkgs.lib.licenses.gpl3Only;
          };
        };
      });
    };
}
