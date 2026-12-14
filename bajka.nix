# Bajkowa Księga public beta. The app runs on amd-pc (nix_dots
# hosts/amd-pc/bajka-demo.nix); a socat forwarder there accepts only this
# host's tailnet IP on :8481. X-Forwarded-For is overwritten with the client
# address so the app's rate limits cannot be spoofed.
{ ... }: {
  services.nginx.commonHttpConfig = ''
    # No query string: emailed links carry one-time tokens.
    log_format bajka_json escape=json '{"time":"$time_iso8601","remote_addr":"$remote_addr","host":"$host","method":"$request_method","uri":"$uri","status":$status,"bytes":$body_bytes_sent,"request_time":$request_time,"user_agent":"$http_user_agent"}';
  '';

  services.nginx.virtualHosts."bajka.flakm.com" = {
    forceSSL = true;
    enableACME = true;
    http2 = true;

    extraConfig = ''
      client_max_body_size 25m;
      ssl_protocols TLSv1.3 TLSv1.2;
      add_header Strict-Transport-Security "max-age=31536000" always;
      access_log /var/log/nginx/bajka_access.log bajka_json;
      error_log /var/log/nginx/bajka_error.log;
    '';

    locations."/" = {
      extraConfig = ''
        proxy_pass http://100.99.19.38:8481;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 120s;
        proxy_send_timeout 120s;
      '';
    };
  };
}
