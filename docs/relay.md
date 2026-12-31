# Your own relay

Peers that cannot connect directly go through a relay, by default the public ones of the iroh
project. You can run [iroh-relay](https://github.com/n0-computer/iroh/tree/main/iroh-relay) on
a server with a public address and a domain name, with ports 80/TCP, 443/TCP and 7842/UDP
open. Install the same version as Tunnel-Connect uses:

```bash
cargo install iroh-relay --version 1.7.0 --features server --locked
```

A configuration with a Let's Encrypt certificate:

```toml
enable_quic_addr_discovery = true
enable_metrics = false

[tls]
hostname = "relay.example.com"
cert_mode = "LetsEncrypt"
contact = "you@example.com"
cert_dir = "/var/lib/iroh-relay"
```

```bash
iroh-relay --config-path /etc/iroh-relay.toml
```

Then give its address to Tunnel-Connect, in the "Options" tab or in the console
(`relay default` goes back to the public relays):

```powershell
.\tunnel-connect-cli.exe relay https://relay.example.com
```

The host's relay is the one that counts: guests learn it with the code. It applies to the
tunnels hosted afterwards; restart for joined ones. Finding a host from its code still uses
the public discovery service of the iroh project. A relay accepts everyone by default: see
its `access` options to restrict it.
