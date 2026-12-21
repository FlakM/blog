{ ... }:

{
  services.nginx.appendHttpConfig = ''
    map $uri $immich_login_key {
      default "";
      "~*^/api/auth/login/?$" $binary_remote_addr;
    }
    limit_req_zone $immich_login_key zone=immich_login:10m rate=10r/m;
  '';

  services.nginx.virtualHosts."immich.public.flakm.com" = {
    forceSSL = true;
    enableACME = true;
    http2 = true;

    extraConfig = ''
      # match internal vhost on odroid (shared/immich.nix)
      client_max_body_size 50000M;
      ssl_protocols TLSv1.3 TLSv1.2;
      limit_req_status 429;

      proxy_headers_hash_max_size 1024;
      proxy_headers_hash_bucket_size 128;

      access_log /var/log/nginx/immich_access.log jellyfin_json;
      error_log /var/log/nginx/immich_error.log;

      if ($allowed_country = no) {
        return 403;
      }
    '';

    locations."/" = {
      proxyWebsockets = true;
      extraConfig = ''
        limit_req zone=immich_login burst=5 nodelay;
        proxy_pass http://10.100.0.2:2283;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_redirect http://10.100.0.2:2283 https://immich.public.flakm.com;
        proxy_buffering off;
        proxy_request_buffering off;
        proxy_read_timeout 600s;
        proxy_send_timeout 600s;
      '';
    };
  };

  # Brute-force protection on the JSON access log (jellyfin_json fields).
  # Pre-create the log so Fail2ban polling does not fail on first boot.
  systemd.tmpfiles.rules = [
    "f /var/log/nginx/immich_access.log 0640 nginx nginx -"
  ];

  services.fail2ban.jails.immich = ''
    enabled = true
    backend = polling
    filter = immich
    logpath = /var/log/nginx/immich_access.log
    findtime = 600
    maxretry = 10
    bantime = 3600
    action = iptables-allports[name=immich]
  '';

  environment.etc."fail2ban/filter.d/immich.conf".text = ''
    [Definition]
    failregex = (?i)^.*"remote_addr":"<HOST>".*"host":"immich\.public\.flakm\.com".*"uri_short":"/api/auth/login[^"]*".*"status":401,.*$
    ignoreregex =
  '';
}
