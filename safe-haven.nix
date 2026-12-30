{ config, lib, ... }:
let
  cfg = config.services.safe-haven;
  # nginx drops inherited headers in any location that adds its own.
  securityHeaders = ''
    add_header X-Content-Type-Options nosniff always;
    add_header Referrer-Policy strict-origin-when-cross-origin always;
    add_header X-Frame-Options DENY always;
  '';
in
{
  options.services.safe-haven = {
    enable = lib.mkEnableOption "the Safe Haven website";
    domain = lib.mkOption {
      type = lib.types.str;
      example = "safehaven.flakm.com";
    };
    root = lib.mkOption {
      type = lib.types.str;
      default = "/nix/var/nix/profiles/safe-haven";
      description = "Directory with the built site.";
    };
    countryVariable = lib.mkOption {
      type = lib.types.str;
      default = "$geoip2_data_country_code";
      description = "nginx variable with the ISO country code of the client.";
    };
  };

  config = lib.mkIf cfg.enable {
    services.nginx = {
      enable = true;
      appendHttpConfig = ''
        map ${cfg.countryVariable} $safe_haven_country_lang {
          default en;
          PL pl;
        }
        map $cookie_lang $safe_haven_lang {
          default $safe_haven_country_lang;
          pl pl;
          en en;
        }
      '';
      virtualHosts.${cfg.domain} = {
        root = cfg.root;
        extraConfig = ''
          error_page 404 /$safe_haven_lang/404.html;
          ${securityHeaders}
        '';
        locations."= /".extraConfig = ''
          ${securityHeaders}
          add_header Cache-Control "private, no-store" always;
          return 302 /$safe_haven_lang/;
        '';
        locations."/".tryFiles = "$uri $uri/ =404";
        locations."~ ^/(css|js)/".extraConfig = "expires max;";
        locations."/fonts/".extraConfig = "expires 30d;";
      };
    };
  };
}
