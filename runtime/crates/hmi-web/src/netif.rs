//! Le reti IPv4 a cui questa macchina è realmente attaccata.
//!
//! Serve a due lati opposti dello stesso problema, ed è per questo che sta in
//! un modulo suo invece che dentro `discover`:
//!
//! - chi **annuncia** (`announce_mdns` nel binario del runtime) deve pubblicare
//!   un indirizzo per ogni rete su cui è raggiungibile, non solo quello della
//!   rotta predefinita;
//! - chi **ascolta** (`discover::pick_address`) deve scegliere, fra gli
//!   indirizzi annunciati, uno che può davvero raggiungere.
//!
//! Perché non basta la rotta predefinita: misurato il 2026-08-24 su un WP630
//! con due schede — `ethernet0` 10.0.1.120/23 (rete d'impianto) ed
//! `ethernet1` 10.0.60.177/24 (rete di campo, metrica più bassa e quindi
//! rotta predefinita). Il runtime annunciava solo 10.0.60.177, e un IDE
//! sulla rete d'impianto non trovava nulla — pur avendo il pannello a due
//! metri e pur risolvendone il nome. Su un pannello industriale due reti sono
//! la norma, non l'eccezione.
//!
//! Perché non si annuncia tutto (`enable_addr_auto` di mdns-sd): pubblica un
//! indirizzo per **ogni** interfaccia, comprese le veth residue dei container e
//! i link-local IPv6 con `%scope`, e un client che ne pescasse uno otterrebbe
//! un URL inutilizzabile — è il difetto che T-49 aveva corretto passando a un
//! indirizzo solo. Qui si tiene il rimedio senza la malattia: tutte le reti
//! vere, nessuna plumbing.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Un indirizzo IPv4 locale con la sua maschera, cioè una rete a cui siamo
/// attaccati.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalNet {
    pub addr: Ipv4Addr,
    pub netmask: Ipv4Addr,
}

impl LocalNet {
    /// Vero se `other` sta nella stessa sottorete di questo indirizzo.
    pub fn contains(&self, other: Ipv4Addr) -> bool {
        let (a, b, m) = (
            u32::from(self.addr),
            u32::from(other),
            u32::from(self.netmask),
        );
        // Una maschera nulla abbraccerebbe l'intero spazio di indirizzi e
        // farebbe passare qualunque cosa per "stessa rete": non è una rete
        // configurata, è un'interfaccia senza informazione utile.
        m != 0 && (a & m) == (b & m)
    }
}

/// Interfacce che non sono reti su cui un altro PC possa trovarci: sono
/// impalcatura di container o di virtualizzazione. Il confronto è sul prefisso
/// del nome perché è così che le nominano podman, docker e libvirt.
const PLUMBING_PREFIXES: [&str; 7] = ["veth", "docker", "podman", "cni-", "br-", "virbr", "tun"];

fn is_plumbing(name: &str) -> bool {
    PLUMBING_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Vero per un indirizzo che non ha senso annunciare né scegliere: loopback
/// (inutile da un'altra macchina), link-local 169.254/16 (autoconfigurazione
/// senza DHCP, raramente la strada buona), broadcast e non specificato.
fn is_unusable(a: Ipv4Addr) -> bool {
    a.is_loopback() || a.is_link_local() || a.is_broadcast() || a.is_unspecified()
}

/// Tutte le reti IPv4 vere di questa macchina, ordinate per indirizzo così che
/// due chiamate diano lo stesso risultato — l'elenco finisce in un annuncio
/// mDNS, e un ordine ballerino renderebbe l'annuncio diverso a ogni riavvio.
///
/// Elenco vuoto se l'enumerazione fallisce: chi chiama deve avere un ripiego,
/// non dare per scontato che ci sia almeno un indirizzo.
pub fn local_nets() -> Vec<LocalNet> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut out: Vec<LocalNet> = ifaces
        .into_iter()
        .filter(|i| !is_plumbing(&i.name))
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !is_unusable(v4.ip) => Some(LocalNet {
                addr: v4.ip,
                netmask: v4.netmask,
            }),
            _ => None,
        })
        .collect();
    out.sort_by_key(|n| u32::from(n.addr));
    out.dedup_by_key(|n| n.addr);
    out
}

// ── «Da fuori»: chi chiama sta fuori dalle reti del pannello? ────────────────
//
// Phase L1 of the plan `2026-12-17-link-remoto-al-sinottico` (decision 5 of the
// maintainer, 17-12-2026): a request is «from outside» when it comes neither
// from the loopback nor from the subnets of the panel's network interfaces. A
// VPN on another subnet counts as outside. From outside the viewer asks for a
// login, and only a user with «Remote access» gets in.
//
// Only the address of the connection counts. `X-Forwarded-For` is written by
// the client, so it is never read here: a reverse proxy in the LAN in front of
// the panel makes every request look local, and the manual says so.

/// Interfaces of a VPN or of a point-to-point link. Their subnet is not the
/// panel's network: a client that reaches the panel through them is outside
/// (decision 5). `tun` is already in [`PLUMBING_PREFIXES`]. `tap` is not here:
/// it is the interface of slirp4netns in a rootless container (`--bridge`),
/// where every request of the LAN arrives from its subnet, and an OpenVPN
/// `tap` is bridged into the LAN, without an address of its own.
const VPN_PREFIXES: [&str; 6] = ["wg", "ppp", "tailscale", "zt", "ipsec", "vti"];

fn is_vpn(name: &str) -> bool {
    VPN_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Is the interface a network of the panel, for the remote access? Not the
/// container plumbing, not a VPN by its name, and not a point-to-point link
/// (`IFF_POINTOPOINT`): a WireGuard or an OpenVPN `tun` can have any name the
/// installer chose, but the kernel marks them point-to-point (review of phase
/// L1, 18-12-2026).
fn rete_del_pannello(name: &str, punto_punto: bool) -> bool {
    !is_plumbing(name) && !is_vpn(name) && !punto_punto
}

/// The IPv4 subnets that count as «inside» for the remote access: every real
/// interface of the panel, link-local 169.254/16 included (a PC on a direct
/// cable with the panel), without the loopback (it is inside by itself), the
/// container plumbing and the VPNs. Empty when the enumeration fails: then
/// only the loopback is inside — less trust, never more.
pub fn reti_per_l_accesso() -> Vec<LocalNet> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut out: Vec<LocalNet> = ifaces
        .into_iter()
        .filter(|i| rete_del_pannello(&i.name, i.is_p2p))
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() && !v4.ip.is_unspecified() => {
                Some(LocalNet {
                    addr: v4.ip,
                    netmask: v4.netmask,
                })
            }
            _ => None,
        })
        .collect();
    out.sort_by_key(|n| u32::from(n.addr));
    out.dedup();
    out
}

/// Is a request from `peer` «from outside» the panel's networks `reti`?
///
/// - IPv4: inside the loopback and the addresses in one of `reti`.
/// - IPv6: inside only the loopback and the link-local `fe80::/10`. A
///   link-local address is not routed, so it reaches the panel only from a
///   link the panel is on. Every other IPv6 address is outside: the panel's
///   global prefixes change with the provider, and a wrong guess would open
///   the door.
/// - An IPv4 address mapped in IPv6 (`::ffff:a.b.c.d`) counts as IPv4.
pub fn richiesta_esterna(peer: IpAddr, reti: &[LocalNet]) -> bool {
    match peer.to_canonical() {
        IpAddr::V4(v4) => !(v4.is_loopback() || reti.iter().any(|n| n.contains(v4))),
        IpAddr::V6(v6) => !(v6.is_loopback() || v6.is_unicast_link_local()),
    }
}

/// How long a reading of the panel's networks is good: a DHCP lease can
/// change them, and the plan asks for a new reading every 60 s.
pub const VALIDITA_RETI: Duration = Duration::from_secs(60);

/// The panel's networks, read again when the last reading is older than
/// [`VALIDITA_RETI`]. The reading is lazy, at the first request that needs
/// it: no task of its own, and no cost on a runtime nobody calls from outside.
pub struct RetiDelPannello {
    leggi: fn() -> Vec<LocalNet>,
    validita: Duration,
    ultima: Mutex<Option<(Instant, Arc<Vec<LocalNet>>)>>,
}

impl RetiDelPannello {
    pub const fn new(leggi: fn() -> Vec<LocalNet>, validita: Duration) -> Self {
        Self {
            leggi,
            validita,
            ultima: Mutex::new(None),
        }
    }

    /// The networks at `ora`: the last reading, or a new one if it is old.
    pub fn a(&self, ora: Instant) -> Arc<Vec<LocalNet>> {
        let mut ultima = self.ultima.lock().unwrap_or_else(|e| e.into_inner());
        match ultima.as_ref() {
            Some((quando, reti)) if ora.saturating_duration_since(*quando) < self.validita => {
                reti.clone()
            }
            _ => {
                let reti = Arc::new((self.leggi)());
                *ultima = Some((ora, reti.clone()));
                reti
            }
        }
    }
}

/// The networks of this machine, for the whole process.
pub static RETI_DEL_PANNELLO: RetiDelPannello =
    RetiDelPannello::new(reti_per_l_accesso, VALIDITA_RETI);

/// Is a request from `peer` «from outside» this panel? Without the address
/// of the connection (a server that does not record it) the answer is yes:
/// never more trust than known. The runtime's server always records it.
pub fn da_fuori(peer: Option<SocketAddr>) -> bool {
    match peer {
        None => true,
        Some(p) => richiesta_esterna(p.ip(), &RETI_DEL_PANNELLO.a(Instant::now())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(addr: &str, mask: &str) -> LocalNet {
        LocalNet {
            addr: addr.parse().unwrap(),
            netmask: mask.parse().unwrap(),
        }
    }

    /// Il caso del WP630: /23 significa che 192.168.0.x e 192.168.1.x sono la
    /// stessa rete. Sbagliarlo (assumendo /24) farebbe scartare proprio
    /// l'indirizzo giusto.
    #[test]
    fn la_maschera_23_unisce_due_terzetti() {
        let n = net("10.0.0.201", "255.255.254.0");
        assert!(n.contains("10.0.1.120".parse().unwrap()));
        assert!(n.contains("10.0.0.5".parse().unwrap()));
        assert!(!n.contains("10.0.60.177".parse().unwrap()));
    }

    #[test]
    fn reti_diverse_non_si_contengono() {
        let n = net("10.0.60.177", "255.255.255.0");
        assert!(!n.contains("10.0.1.120".parse().unwrap()));
        assert!(n.contains("10.0.60.9".parse().unwrap()));
    }

    #[test]
    fn maschera_nulla_non_abbraccia_tutto() {
        let n = net("10.0.0.1", "0.0.0.0");
        assert!(!n.contains("10.0.1.1".parse().unwrap()),
            "una maschera nulla non è una rete configurata: non deve far passare qualunque indirizzo");
    }

    #[test]
    fn le_interfacce_dei_container_sono_impalcatura() {
        for name in [
            "veth58fbd0f",
            "docker0",
            "podman1",
            "cni-podman0",
            "br-1a2b",
            "virbr0",
        ] {
            assert!(is_plumbing(name), "{name} andrebbe scartata");
        }
        for name in [
            "eth0",
            "ethernet0",
            "ethernet1",
            "ens192",
            "wlan0",
            "enp3s0",
        ] {
            assert!(!is_plumbing(name), "{name} è una rete vera");
        }
    }

    #[test]
    fn loopback_e_link_local_non_si_annunciano() {
        assert!(is_unusable("127.0.0.1".parse().unwrap()));
        assert!(is_unusable("169.254.10.3".parse().unwrap()));
        assert!(is_unusable("0.0.0.0".parse().unwrap()));
        assert!(!is_unusable("10.0.1.120".parse().unwrap()));
        assert!(!is_unusable("10.20.30.40".parse().unwrap()));
    }

    // ── «Da fuori» (phase L1 of the remote link) ─────────────────────────────

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    /// The panel of the plan: a /23 plant network and a /24 field network.
    fn reti_wp630() -> Vec<LocalNet> {
        vec![
            net("10.0.0.201", "255.255.254.0"),
            net("10.0.60.177", "255.255.255.0"),
        ]
    }

    #[test]
    fn ipv4_loopback_and_the_panel_subnets_are_inside() {
        let reti = reti_wp630();
        for inside in [
            "127.0.0.1",
            "127.0.0.53",
            "10.0.1.77",
            "10.0.0.5",
            "10.0.60.9",
        ] {
            assert!(!richiesta_esterna(ip(inside), &reti), "{inside} is inside");
        }
    }

    #[test]
    fn ipv4_out_of_the_panel_subnets_is_outside() {
        let reti = reti_wp630();
        // Internet, another LAN, and a VPN on another subnet (decision 5).
        for outside in [
            "198.51.100.4",
            "10.0.2.10",
            "10.8.0.6",
            "169.254.3.4",
            "0.0.0.0",
        ] {
            assert!(
                richiesta_esterna(ip(outside), &reti),
                "{outside} is outside"
            );
        }
        // Without any network read, only the loopback is inside.
        assert!(richiesta_esterna(ip("10.0.1.77"), &[]));
        assert!(!richiesta_esterna(ip("127.0.0.1"), &[]));
    }

    #[test]
    fn ipv6_inside_is_only_the_loopback_and_link_local() {
        let reti = reti_wp630();
        assert!(!richiesta_esterna(ip("::1"), &reti));
        assert!(!richiesta_esterna(ip("fe80::1c2b:3aff:fe4d:5e6f"), &reti));
        for outside in ["2001:db8::1", "fd00::5", "fec0::1", "::"] {
            assert!(
                richiesta_esterna(ip(outside), &reti),
                "{outside} is outside"
            );
        }
    }

    #[test]
    fn an_ipv4_mapped_in_ipv6_counts_as_ipv4() {
        let reti = reti_wp630();
        assert!(!richiesta_esterna(ip("::ffff:10.0.1.77"), &reti));
        assert!(!richiesta_esterna(ip("::ffff:127.0.0.1"), &reti));
        assert!(richiesta_esterna(ip("::ffff:198.51.100.4"), &reti));
    }

    #[test]
    fn without_the_address_of_the_connection_it_is_outside() {
        assert!(da_fuori(None));
        assert!(!da_fuori(Some("127.0.0.1:40000".parse().unwrap())));
        assert!(!da_fuori(Some("[::1]:40000".parse().unwrap())));
        assert!(da_fuori(Some("198.51.100.4:40000".parse().unwrap())));
    }

    #[test]
    fn the_vpn_interfaces_are_not_the_panel_network() {
        for name in ["wg0", "ppp0", "tailscale0", "ztabcdef"] {
            assert!(is_vpn(name), "{name} is a VPN");
        }
        for name in ["eth0", "ethernet1", "wlan0", "br0", "enp3s0", "tap0"] {
            assert!(!is_vpn(name), "{name} is a real network");
        }
    }

    /// A VPN with a name of its own is still a VPN: the kernel marks it
    /// point-to-point. The plumbing and the named VPNs stay out as before.
    #[test]
    fn a_point_to_point_link_is_not_the_panel_network() {
        assert!(rete_del_pannello("eth0", false));
        assert!(rete_del_pannello("wlan0", false));
        assert!(
            !rete_del_pannello("ufficio", true),
            "a WireGuard named by hand"
        );
        assert!(
            !rete_del_pannello("vpn0", true),
            "an OpenVPN tun named by hand"
        );
        assert!(!rete_del_pannello("wg0", false));
        assert!(!rete_del_pannello("veth1234", false));
    }

    static LETTURE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn lettura_contata() -> Vec<LocalNet> {
        let n = LETTURE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // The first reading is the old network, the next ones the new lease.
        if n == 0 {
            vec![net("10.0.1.10", "255.255.255.0")]
        } else {
            vec![net("10.0.5.10", "255.255.255.0")]
        }
    }

    /// The list is read again after 60 s, not at every request: a DHCP
    /// lease that changes the network is seen within a minute.
    #[test]
    fn the_network_list_is_read_again_after_the_validity() {
        let reti = RetiDelPannello::new(lettura_contata, VALIDITA_RETI);
        let t0 = Instant::now();
        let prima = reti.a(t0);
        assert!(!richiesta_esterna(ip("10.0.1.77"), &prima));
        // Within the validity: the same reading, no new enumeration.
        let ancora = reti.a(t0 + Duration::from_secs(59));
        assert!(Arc::ptr_eq(&prima, &ancora));
        assert_eq!(LETTURE.load(std::sync::atomic::Ordering::SeqCst), 1);
        // After it: the new lease, and the old network is outside now.
        let dopo = reti.a(t0 + Duration::from_secs(60));
        assert_eq!(LETTURE.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert!(richiesta_esterna(ip("10.0.1.77"), &dopo));
        assert!(!richiesta_esterna(ip("10.0.5.77"), &dopo));
    }

    /// The real reading never has the loopback or the plumbing: the loopback
    /// is inside by itself, the plumbing is not a network of the panel.
    #[test]
    fn the_real_reading_has_no_loopback() {
        for n in reti_per_l_accesso() {
            assert!(!n.addr.is_loopback(), "{n:?}");
        }
    }
}
