{ system, lib, pkgs, modulesPath, backend, static, config, bootstrapSsh ? false, ... }: {
  imports = [
    # Adds availableKernelModules, kernelModules for instances running under QEMU (Ie Hetzner Cloud)
    (modulesPath + "/profiles/qemu-guest.nix")
    # Contains the configuration for the disk layout
    ./disk-config.nix
    backend.nixosModules.x86_64-linux.default
    static.nixosModules.x86_64-linux.default
    ./jellyfin.nix
    ./ntfy.nix
    ./immich.nix
    ./bajka.nix
    ./safe-haven.nix
  ];

  # Sops configuration for secrets management
  sops = {
    defaultSopsFile = ./secrets/secrets.yaml;
    # Using GPG keys with SSH key paths
    gnupg.sshKeyPaths = [ "/etc/ssh/ssh_host_rsa_key" ];
    secrets = {
      coralogix_send_data_key = {
        mode = "0400";
      };
      plausible_secret_key_base = {
        mode = "0400";
      };
      mastodon_access_token = {
        mode = "0400";
      };
    };
  };

  # enable experimental features flakes and nix-command
  nix = {
    extraOptions = ''
      experimental-features = nix-command flakes
    '';
  };



  nix.gc = {
    automatic = true;
    dates = "weekly";
    options = "--delete-older-than 10d";
  };

  # Daily upgrade from the public flake, so security fixes land without a
  # manual deploy. `submodules=1` is required: the Hugo theme
  # (blog-static/themes/hugo-coder) is a git submodule and is not included in
  # a plain github: tarball.
  #
  # nixpkgs is refreshed in-memory on every run: `--override-input nixpkgs
  # github:NixOS/nixpkgs/nixos-26.05` resolves the latest branch head and
  # `--no-write-lock-file` stops Nix from trying to rewrite the lock of the
  # read-only GitHub flake source. The committed flake.lock is only the
  # baseline for every other input.
  system.autoUpgrade = {
    enable = !bootstrapSsh;
    operation = "switch";
    flake = "git+https://github.com/FlakM/blog?submodules=1#blog";
    flags = [
      "-L"
      "--override-input" "nixpkgs" "github:NixOS/nixpkgs/nixos-26.05"
      "--no-write-lock-file"
    ];
    dates = "04:00";
    randomizedDelaySec = "10min";
    # Kernel/initrd changes need a reboot; keep it inside a quiet window.
    allowReboot = true;
    rebootWindow = {
      lower = "04:00";
      upper = "05:00";
    };
  };


  # Use the GRUB 2 boot loader.
  boot.loader.grub = {
    # no need to set devices, disko will add all devices that have a EF02 partition to the list already
    # devices = [ ];
    efiSupport = true;
    efiInstallAsRemovable = true;
  };

  services.openssh = {
    enable = true;
    openFirewall = false;
    settings = {
      KbdInteractiveAuthentication = false;
      PasswordAuthentication = false;
      PermitRootLogin = "prohibit-password";
    };
  };

  # Enable ssh access to the root user
  users.users.root.openssh.authorizedKeys.keys = [
    "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAACAQDh6bzSNqVZ1Ba0Uyp/EqThvDdbaAjsJ4GvYN40f/p9Wl4LcW/MQP8EYLvBTqTluAwRXqFa6fVpa0Y9Hq4kyNG62HiMoQRjujt6d3b+GU/pq7NN8+Oed9rCF6TxhtLdcvJWHTbcq9qIGs2s3eYDlMy+9koTEJ7Jnux0eGxObUaGteQUS1cOZ5k9PQg+WX5ncWa3QvqJNxx446+OzVoHgzZytvXeJMg91gKN9wAhKgfibJ4SpQYDHYcTrOILm7DLVghrcU2aFqLKVTrHSWSugfLkqeorRadHckRDr2VUzm5eXjcs4ESjrG6viKMKmlF1wxHoBrtfKzJ1nR8TGWWeH9NwXJtQ+qRzAhnQaHZyCZ6q4HvPlxxXOmgE+JuU6BCt6YPXAmNEMdMhkqYis4xSzxwWHvko79NnKY72pOIS2GgS6Xon0OxLOJ0mb66yhhZB4hUBb02CpvCMlKSLtvnS+2IcSGeSQBnwBw/wgp1uhr9ieUO/wY5K78w2kYFhR6Iet55gutbikSqDgxzTmuX3Mkjq0L/MVUIRAdmOysrR2Lxlk692IrNYTtUflQLsSfzrp6VQIKPxjfrdFhHIfbPoUdfMf+H06tfwkGONgcej56/fDjFbaHouZ357wcuwDsuMGNRCdyW7QyBXF/Wi28nPq/KSeOdCy+q9KDuOYsX9n/5Rsw== cardno:000614320136"
  ];

  networking.hostName = "hetzner-blog";

  # Pre-create nginx log dir for fail2ban polling logs; nginx opens as nginx.
  systemd.tmpfiles.rules = [
    "d /var/log/nginx 0750 nginx nginx -"
  ];

  networking.firewall = {
    enable = true;
    allowedTCPPorts = [ 80 443 ] ++ lib.optional bootstrapSsh 22;
    interfaces.tailscale0.allowedTCPPorts = [ 22 5201 ];
    interfaces.tailscale0.allowedUDPPorts = [ 5201 ];
  };

  services.iperf3.enable = true;


  services = {
    backend = {
      enable = true;
      domain = "blog.flakm.com";
      fediverse_domain = "fedi.flakm.com";
      preferred_mastodon_instance = "hachyderm.io";
      mastodon_access_token_file = config.sops.secrets.mastodon_access_token.path;
      posts_path = "${static.packages.x86_64-linux.default}/bloglist.json";
    };

    static-website = {
      enable = true;
      domain = "blog.flakm.com";
    };

    postgresql = {
      enable = true;
      package = pkgs.postgresql_15;

      ensureDatabases = [ "blog" ];
      ensureUsers = [
        {
          name = "blog";
          ensureDBOwnership = true;
        }
      ];

      # Set a password for the blog user (this should be changed in production)
      initialScript = pkgs.writeText "backend-initScript" ''
        CREATE USER IF NOT EXISTS blog WITH PASSWORD 'blog';
        ALTER USER blog CREATEDB;
        GRANT ALL PRIVILEGES ON DATABASE blog TO blog;
      '';

      authentication = pkgs.lib.mkOverride 10 ''
        # Allow local connections from the blog user
        local   blog        blog                    trust
        host    blog        blog    127.0.0.1/32    trust
        host    blog        blog    ::1/128         trust
        # Default entries
        local   all         all                     trust
        host    all         all     127.0.0.1/32    ident
        host    all         all     ::1/128         ident
      '';
    };

    # OpenTelemetry Collector for observability
    opentelemetry-collector = {
      enable = true;
      package = pkgs.opentelemetry-collector-contrib;

      settings = {
        receivers = {
          otlp = {
            protocols = {
              grpc = {
                endpoint = "127.0.0.1:4317";
              };
              http = {
                endpoint = "127.0.0.1:4318";
              };
            };
          };
          prometheus = {
            config = {
              scrape_configs = [
                {
                  job_name = "backend-metrics";
                  static_configs = [
                    {
                      targets = [ "localhost:9090" ];
                    }
                  ];
                  scrape_interval = "15s";
                  metrics_path = "/metrics";
                }
              ];
            };
          };
          journald = {
            directory = "/var/log/journal";
            units = [ "backend.service" "postgresql.service" ];
          };
          filelog = {
            include = [
              "/var/log/nginx/access.log"
              "/var/log/nginx/error.log"
              "/var/log/postgresql/*.log"
            ];
            start_at = "end";
          };
          "filelog/jellyfin" = {
            include = [
              "/var/log/jellyfin/*.log"
              "/var/log/jellyfin/log*.log"
            ];
            start_at = "end";
          };
          "filelog/jellyfin-nginx" = {
            include = [
              "/var/log/nginx/jellyfin_access.log"
            ];
            start_at = "end";
          };
          "filelog/ntfy-nginx" = {
            include = [
              "/var/log/nginx/ntfy_access.log"
            ];
            start_at = "end";
          };
          "filelog/immich-nginx" = {
            include = [
              "/var/log/nginx/immich_access.log"
            ];
            start_at = "end";
          };
        };

        processors = {
          "batch/traces" = {
            timeout = "1s";
            send_batch_size = 50;
          };
          "batch/metrics" = {
            timeout = "60s";
          };
          batch = {
            send_batch_size = 1024;
            send_batch_max_size = 2048;
            timeout = "1s";
          };
          resource = {
            attributes = [
              {
                key = "service.name";
                value = "blog-backend";
                action = "upsert";
              }
              {
                key = "deployment.environment";
                value = "production";
                action = "upsert";
              }
            ];
          };
          "transform/log_body_object" = {
            log_statements = [
              {
                context = "log";
                statements = [
                  ''set(body, {"message": body}) where IsString(body)''
                ];
              }
            ];
          };
          "resource/jellyfin" = {
            attributes = [
              {
                key = "service.name";
                value = "jellyfin";
                action = "upsert";
              }
              {
                key = "service.namespace";
                value = "media";
                action = "upsert";
              }
              {
                key = "deployment.environment";
                value = "production";
                action = "upsert";
              }
            ];
          };
          "resource/jellyfin-proxy" = {
            attributes = [
              {
                key = "service.name";
                value = "nginx";
                action = "upsert";
              }
              {
                key = "service.instance.id";
                value = "jellyfin-proxy";
                action = "upsert";
              }
              {
                key = "deployment.environment";
                value = "production";
                action = "upsert";
              }
            ];
          };
          "resource/ntfy-proxy" = {
            attributes = [
              {
                key = "service.name";
                value = "nginx";
                action = "upsert";
              }
              {
                key = "service.instance.id";
                value = "ntfy-proxy";
                action = "upsert";
              }
              {
                key = "deployment.environment";
                value = "production";
                action = "upsert";
              }
            ];
          };
          "resource/immich-proxy" = {
            attributes = [
              {
                key = "service.name";
                value = "nginx";
                action = "upsert";
              }
              {
                key = "service.instance.id";
                value = "immich-proxy";
                action = "upsert";
              }
              {
                key = "deployment.environment";
                value = "production";
                action = "upsert";
              }
            ];
          };
        };

        exporters = {
          coralogix = {
            domain = "eu2.coralogix.com";
            private_key = "\${CORALOGIX_PRIVATE_KEY}";
            application_name = "blog-system";
            subsystem_name = "blog-backend";
            timeout = "30s";
          };
          "coralogix/jellyfin" = {
            domain = "eu2.coralogix.com";
            private_key = "\${CORALOGIX_PRIVATE_KEY}";
            application_name = "jellyfin";
            subsystem_name = "server";
            timeout = "30s";
          };
          "coralogix/jellyfin-proxy" = {
            domain = "eu2.coralogix.com";
            private_key = "\${CORALOGIX_PRIVATE_KEY}";
            application_name = "jellyfin";
            subsystem_name = "nginx-proxy";
            timeout = "30s";
          };
          "coralogix/ntfy-proxy" = {
            domain = "eu2.coralogix.com";
            private_key = "\${CORALOGIX_PRIVATE_KEY}";
            application_name = "ntfy";
            subsystem_name = "nginx-proxy";
            timeout = "30s";
          };
          "coralogix/immich-proxy" = {
            domain = "eu2.coralogix.com";
            private_key = "\${CORALOGIX_PRIVATE_KEY}";
            application_name = "immich";
            subsystem_name = "nginx-proxy";
            timeout = "30s";
          };
        };

        service = {
          pipelines = {
            traces = {
              receivers = [ "otlp" ];
              processors = [ "resource" "batch/traces" ];
              exporters = [ "coralogix" ];
            };
            metrics = {
              receivers = [ "otlp" "prometheus" ];
              processors = [ "resource" "batch/metrics" ];
              exporters = [ "coralogix" ];
            };
            logs = {
              receivers = [ "otlp" "journald" "filelog" ];
              processors = [ "resource" "transform/log_body_object" "batch" ];
              exporters = [ "coralogix" ];
            };
            "logs/jellyfin" = {
              receivers = [ "filelog/jellyfin" ];
              processors = [ "resource/jellyfin" "transform/log_body_object" "batch" ];
              exporters = [ "coralogix/jellyfin" ];
            };
            "logs/jellyfin-proxy" = {
              receivers = [ "filelog/jellyfin-nginx" ];
              processors = [ "resource/jellyfin-proxy" "transform/log_body_object" "batch" ];
              exporters = [ "coralogix/jellyfin-proxy" ];
            };
            "logs/ntfy-proxy" = {
              receivers = [ "filelog/ntfy-nginx" ];
              processors = [ "resource/ntfy-proxy" "transform/log_body_object" "batch" ];
              exporters = [ "coralogix/ntfy-proxy" ];
            };
            "logs/immich-proxy" = {
              receivers = [ "filelog/immich-nginx" ];
              processors = [ "resource/immich-proxy" "transform/log_body_object" "batch" ];
              exporters = [ "coralogix/immich-proxy" ];
            };
          };
        };
      };
    };

    nginx = {
      enable = true;
      appendHttpConfig = ''
        # The requested path, before index or error page rewrites, without the query
        map $request_uri $request_path {
          "~^(?<requested>[^?]*)" $requested;
        }

        # JSON access logs for easier ingestion (e.g., Coralogix)
        log_format main_json escape=json
          '{'
            '"time":"$time_iso8601",'
            '"remote_addr":"$remote_addr",'
            '"host":"$host",'
            '"method":"$request_method",'
            '"uri":"$request_path",'
            '"status":$status,'
            '"bytes_sent":$body_bytes_sent,'
            '"request_time":$request_time,'
            '"referer":"$http_referer",'
            '"user_agent":"$http_user_agent"'
          '}';

        access_log /var/log/nginx/access.log main_json;
        error_log /var/log/nginx/error.log;
      '';



      virtualHosts."blog.flakm.com" = {
        forceSSL = true;
        enableACME = true;
        serverAliases = [ "flakm.com" ];
        locations."= /photo-recovery/" = {
          extraConfig = ''
            default_type text/plain;
            add_header Cache-Control "private, no-store";
            return 200 "Archive: https://flakm.com/photo-recovery/recovered-ok-photos.zip\nPassword: request it out of band.\n";
          '';
        };
        locations."= /photo-recovery/recovered-ok-photos.zip" = {
          alias = "/var/www/photo-recovery/recovered-ok-photos.zip";
          extraConfig = ''
            default_type application/zip;
            add_header Cache-Control "private, no-store";
          '';
        };
      };
      virtualHosts."tata.flakm.com" = {
        forceSSL = true;
        enableACME = true;
        root = pkgs.runCommand "tata-static" { } ''
          mkdir -p $out
          cp ${./tata/index.html} $out/index.html
        '';
      };
      virtualHosts."safehaven.flakm.com" = {
        forceSSL = true;
        enableACME = true;
      };
      virtualHosts."portal.flakm.com" = {
        enableACME = true;
        forceSSL = true;
        extraConfig = ''
          return 410;
        '';
      };
      virtualHosts."cegielnia.flakm.com" = {
        enableACME = true;
        forceSSL = true;
        extraConfig = ''
          return 410;
        '';
      };
      commonHttpConfig =
        let
          realIpsFromList = lib.strings.concatMapStringsSep "\n" (x: "set_real_ip_from  ${x};");
          fileToList = x: lib.strings.splitString "\n" (builtins.readFile x);
          cfipv4 = fileToList (pkgs.fetchurl {
            url = "https://www.cloudflare.com/ips-v4";
            sha256 = "0ywy9sg7spafi3gm9q5wb59lbiq0swvf0q3iazl0maq1pj1nsb7h";
          });
          cfipv6 = fileToList (pkgs.fetchurl {
            url = "https://www.cloudflare.com/ips-v6";
            sha256 = "1ad09hijignj6zlqvdjxv7rjj8567z357zfavv201b9vx3ikk7cy";
          });
        in
        ''
          ${realIpsFromList cfipv4}
          ${realIpsFromList cfipv6}
          real_ip_header CF-Connecting-IP;
        '';
    };
  };

  services.safe-haven = {
    enable = true;
    domain = "safehaven.flakm.com";
  };

  security.acme = {
    acceptTerms = true;
    certs = {
      "blog.flakm.com".email = "me@flakm.com";
      "fedi.flakm.com".email = "me@flakm.com";
      "tata.flakm.com".email = "me@flakm.com";
      "jellyfin.public.flakm.com".email = "me@flakm.com";
      "audiobookshelf.public.flakm.com".email = "me@flakm.com";
      "ntfy.public.flakm.com".email = "me@flakm.com";
      "portal.flakm.com".email = "me@flakm.com";
      "cegielnia.flakm.com".email = "me@flakm.com";
      "immich.public.flakm.com".email = "me@flakm.com";
      "safehaven.flakm.com".email = "me@flakm.com";
    };
  };

  system.stateVersion = "23.11";

  environment.systemPackages = with pkgs; [
    git
    vim
    tmux
    htop
    curl
    jq
    sqlite
    postgresql_15
    ponysay
  ];

  services.tailscale = {
    enable = true;
    openFirewall = true;
  };

  # Configure OpenTelemetry collector service to load SOPS secret as environment variable  
  systemd.services.opentelemetry-collector = {
    serviceConfig = {
      EnvironmentFile = "/run/secrets/coralogix_send_data_key";
      SupplementaryGroups = [ "nginx" ];
    };
  };

}
