//! registry/deploy/: the reverse proxy keeps no log and forwards nothing about who asked, and the
//! service's unit keeps its hardening (registry/README.md, "Never"). Each rule is shown to fire on a
//! changed copy.

const NGINX: &str = include_str!("../../../deploy/nginx.conf");
const SERVICE: &str = include_str!("../../../deploy/keepcrypt-registry.service");
const EXPORT: &str = include_str!("../../../deploy/keepcrypt-registry-export.service");
const INSTALL: &str = include_str!("../../../deploy/keepcrypt-registry-install.service");
const SOCKET: &str = include_str!("../../../deploy/keepcrypt-registry.socket");

/// nginx's statements: comments and line breaks gone, split at `;`, `{` and `}`.
fn statements(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut now = String::new();
    for line in text.lines() {
        let line = line.split('#').next().expect("a first part");
        for c in line.chars().chain([' ']) {
            if matches!(c, ';' | '{' | '}') {
                let statement = now.split_whitespace().collect::<Vec<_>>().join(" ");
                if !statement.is_empty() {
                    out.push(statement);
                }
                now.clear();
            } else {
                now.push(c);
            }
        }
    }
    assert!(now.trim().is_empty(), "an unfinished statement");
    out
}

/// What breaks the proxy's rules.
fn proxy_problems(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let all = statements(text);
    for statement in &all {
        let mut words = statement.split(' ');
        let directive = words.next().expect("a word");
        let rest: Vec<&str> = words.collect();
        let allowed = match directive {
            "access_log" => rest == ["off"],
            "error_log" => rest == ["/dev/null", "crit"],
            // Only these reach the server; every header of the client's is dropped.
            "proxy_pass_request_headers"
            | "gzip"
            | "server_tokens"
            | "proxy_cache"
            | "ssl_session_tickets"
            | "http2_push_preload"
            | "proxy_store" => rest == ["off"],
            "proxy_set_header" => {
                rest == ["Host", "\"registry\""]
                    || rest == ["Content-Type", "$content_type"]
                    || rest == ["Connection", "\"\""]
            }
            "proxy_max_temp_file_size" => rest == ["0"],
            "client_max_body_size" => rest == ["256"],
            // No per-address limits, no module that keeps or sends a request, no include of either.
            "limit_req"
            | "limit_req_zone"
            | "limit_conn"
            | "limit_conn_zone"
            | "log_format"
            | "log_subrequest"
            | "mirror"
            | "auth_request"
            | "include"
            | "load_module"
            | "geo"
            | "geoip_country"
            | "geoip2"
            | "userid"
            | "map"
            | "set"
            | "env"
            | "proxy_bind"
            | "real_ip_header"
            | "set_real_ip_from"
            | "proxy_protocol"
            | "open_log_file_cache"
            | "debug_connection"
            | "perl"
            | "js_import"
            | "proxy_cache_path"
            | "fastcgi_pass"
            | "uwsgi_pass"
            | "client_body_in_file_only" => false,
            _ => true,
        };
        let lower = statement.to_lowercase();
        let names_the_client = [
            "x-real-ip",
            "x-forwarded",
            "\"forwarded\"",
            "user-agent",
            "$remote_",
            "$http_",
            "$proxy_add_x_forwarded",
            "$binary_remote",
            "$realip",
            "$cookie_",
            "$proxy_protocol",
            "$ssl_client",
            "proxy_protocol",
            "referer",
        ]
        .iter()
        .any(|name| lower.contains(name));
        if !allowed || names_the_client {
            problems.push(statement.clone());
        }
    }
    for needed in [
        "access_log off",
        "error_log /dev/null crit",
        "proxy_pass_request_headers off",
        "gzip off",
        "client_max_body_size 256",
        "server_tokens off",
        "proxy_max_temp_file_size 0",
    ] {
        if !all.iter().any(|statement| statement == needed) {
            problems.push(format!("missing: {needed}"));
        }
    }
    problems
}

#[test]
fn the_proxy_keeps_and_forwards_nothing() {
    assert_eq!(proxy_problems(NGINX), Vec::<String>::new());
    // Comments do not count.
    assert!(!proxy_problems(&NGINX.replace("access_log off;", "# access_log off;")).is_empty());
    for (from, to) in [
        ("access_log off;", "access_log /var/log/nginx/access.log;"),
        (
            "access_log off;",
            "access_log off; access_log syslog:server=127.0.0.1;",
        ),
        ("access_log off;", ""),
        (
            "error_log /dev/null crit;",
            "error_log /var/log/nginx/error.log;",
        ),
        ("error_log /dev/null crit;", "error_log /dev/null info;"),
        ("error_log /dev/null crit;", ""),
        ("proxy_pass_request_headers off;", ""),
        (
            "proxy_pass_request_headers off;",
            "proxy_pass_request_headers on;",
        ),
        (
            "proxy_pass_request_headers off;",
            "proxy_pass_request_headers off; proxy_set_header X-Real-IP $remote_addr;",
        ),
        (
            "proxy_pass_request_headers off;",
            "proxy_pass_request_headers off; proxy_set_header x-forwarded-for $proxy_add_x_forwarded_for;",
        ),
        (
            "proxy_pass_request_headers off;",
            "proxy_pass_request_headers off; proxy_set_header User-Agent $http_user_agent;",
        ),
        (
            "proxy_pass_request_headers off;",
            "proxy_pass_request_headers off; proxy_set_header Cookie $http_cookie;",
        ),
        (
            "proxy_pass_request_headers off;",
            "proxy_pass_request_headers off; add_header X-You $remote_addr;",
        ),
        (
            "proxy_pass_request_headers off;",
            "proxy_pass_request_headers off; limit_req zone=a;",
        ),
        (
            "proxy_pass_request_headers off;",
            "proxy_pass_request_headers off; include /etc/nginx/extra.conf;",
        ),
        ("gzip off;", "gzip on;"),
        ("client_max_body_size 256;", "client_max_body_size 1m;"),
        ("proxy_max_temp_file_size 0;", ""),
    ] {
        let changed = NGINX.replacen(from, to, 1);
        assert_ne!(changed, NGINX, "{from}");
        assert!(!proxy_problems(&changed).is_empty(), "{from} > {to}");
    }
}

/// The settings every unit of the service must have.
const HARDENING: [&str; 25] = [
    "User=keepcrypt-registry",
    "DynamicUser=yes",
    "StateDirectory=keepcrypt-registry",
    "StateDirectoryMode=0700",
    "UMask=0077",
    "ProtectSystem=strict",
    "ProtectHome=yes",
    "PrivateTmp=yes",
    "PrivateDevices=yes",
    "PrivateNetwork=yes",
    "RestrictAddressFamilies=AF_UNIX",
    "IPAddressDeny=any",
    "NoNewPrivileges=yes",
    "CapabilityBoundingSet=",
    "ProtectKernelTunables=yes",
    "ProtectKernelModules=yes",
    "ProtectKernelLogs=yes",
    "ProtectControlGroups=yes",
    "ProtectProc=invisible",
    "RestrictNamespaces=yes",
    "LockPersonality=yes",
    "MemoryDenyWriteExecute=yes",
    "SystemCallFilter=@system-service",
    "LimitCORE=0",
    "StandardOutput=null",
];

fn unit_problems(text: &str) -> Vec<&'static str> {
    let lines: Vec<&str> = text.lines().collect();
    HARDENING
        .into_iter()
        .filter(|needed| {
            let key = needed.split_inclusive('=').next().expect("a key");
            let set: Vec<&str> = lines
                .iter()
                .copied()
                .filter(|line| line.starts_with(key))
                .collect();
            // Set once, to this value: a second line would add to it or undo it.
            set != [*needed]
        })
        .collect()
}

#[test]
fn the_units_keep_their_hardening() {
    for unit in [SERVICE, EXPORT, INSTALL] {
        assert_eq!(unit_problems(unit), Vec::<&str>::new());
        for setting in HARDENING {
            assert_eq!(
                unit_problems(&unit.replace(&format!("{setting}\n"), "")),
                [setting]
            );
            assert_eq!(unit_problems(&format!("{unit}{setting}x\n")), [setting]);
        }
    }
    assert!(SERVICE.contains("StandardInput=socket\n") && SERVICE.contains("--listen stdin"));
    assert!(SOCKET.contains("ListenStream=/run/keepcrypt-registry/registry.sock\n"));
    assert!(NGINX.contains("http://unix:/run/keepcrypt-registry/registry.sock"));
    for unit in [SERVICE, EXPORT, INSTALL, SOCKET] {
        // No key of a person or a log in any of them.
        assert!(
            !unit.contains("PRIVATE KEY")
                && !unit.contains("ListenStream=0")
                && !unit.contains("tee ")
        );
    }
}
