//! Il motore Modbus su un dispositivo finto (Fase 3, 04-10-2026): niente rete,
//! solo registri in memoria, eccezioni e guasti a comando.

use super::*;
use hmi_core::{Forma, Membro, TagDef, TypeDef};
use std::collections::HashMap;

#[derive(Default)]
struct Finto {
    registri: HashMap<u16, u16>,
    bit: HashMap<u16, bool>,
    /// Indirizzi a cui il dispositivo risponde con un'eccezione.
    eccezioni: HashSet<u16>,
    /// Ogni operazione fallisce come una connessione chiusa.
    caduto: bool,
    scritture: Vec<(u16, Vec<u16>)>,
    /// Il dispositivo selezionato sul bus (bus e dispositivi, 04-10-2026).
    unita: u8,
    /// Registri propri di un'unità: vincono su `registri`.
    per_unita: HashMap<(u8, u16), u16>,
    /// Unità che non rispondono mai (la richiesta resta appesa).
    mute: HashSet<u8>,
    /// Le unità a cui sono andate le scritture, in ordine.
    scritture_a: Vec<u8>,
    /// Quante letture sono arrivate al dispositivo.
    letture: u32,
    /// Registers the device refuses to write (a Modbus exception).
    scritture_rifiutate: HashSet<u16>,
    /// Registers whose write never gets an answer (the request hangs).
    scritture_mute: HashSet<u16>,
}

impl Dispositivo for Finto {
    async fn leggi(&mut self, area: AreaModbus, addr: u16, n: u16) -> io::Result<Letti> {
        self.letture += 1;
        if self.mute.contains(&self.unita) {
            std::future::pending::<()>().await;
        }
        if self.caduto {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "chiuso"));
        }
        if self.eccezioni.contains(&addr) {
            return Err(io::Error::other("Illegal data address"));
        }
        Ok(if area.a_bit() {
            Letti::Bit(
                (addr..addr + n)
                    .map(|a| *self.bit.get(&a).unwrap_or(&false))
                    .collect(),
            )
        } else {
            Letti::Registri(
                (addr..addr + n)
                    .map(|a| {
                        *self
                            .per_unita
                            .get(&(self.unita, a))
                            .or(self.registri.get(&a))
                            .unwrap_or(&0)
                    })
                    .collect(),
            )
        })
    }
    async fn scrivi_registri(&mut self, addr: u16, regs: &[u16]) -> io::Result<()> {
        if self.mute.contains(&self.unita) {
            std::future::pending::<()>().await;
        }
        if self.caduto {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "chiuso"));
        }
        if self.scritture_mute.contains(&addr) {
            std::future::pending::<()>().await;
        }
        if self.scritture_rifiutate.contains(&addr) {
            return Err(io::Error::other("Illegal data value"));
        }
        for (i, r) in regs.iter().enumerate() {
            self.registri.insert(addr + i as u16, *r);
        }
        self.scritture.push((addr, regs.to_vec()));
        self.scritture_a.push(self.unita);
        Ok(())
    }
    async fn scrivi_bit(&mut self, addr: u16, bit: &[bool]) -> io::Result<()> {
        if self.mute.contains(&self.unita) {
            std::future::pending::<()>().await;
        }
        for (i, b) in bit.iter().enumerate() {
            self.bit.insert(addr + i as u16, *b);
        }
        Ok(())
    }
    fn imposta_unita(&mut self, unita: u8) {
        self.unita = unita;
    }
}

fn mappa(tag: &str, address: u16, area: AreaModbus) -> RegisterMapping {
    RegisterMapping {
        tag: tag.into(),
        address,
        scale: 1.0,
        area,
        formato: None,
        bit: None,
        sola_lettura: false,
        min: None,
        max: None,
        testi: None,
    }
}

fn membro(nome: &str, tipo: &str) -> Membro {
    serde_yaml::from_str(&format!("name: {nome}\ndata_type: {tipo}\n")).unwrap()
}

/// Un `TagDb` con i tipi installati come fa `apply_tags`.
async fn db_con(tags: &[TagDef], types: &[TypeDef]) -> TagDb {
    let db = TagDb::new(64);
    let mut tipi = HashMap::new();
    let mut forme = HashMap::new();
    for t in tags {
        match Forma::da_tag(t, types).unwrap() {
            Some(f) => {
                for fo in f.foglie(&t.id, types) {
                    tipi.insert(fo.percorso.clone(), fo.tipo.nome());
                }
                db.set(t.id.clone(), f.valore_iniziale(), TagQuality::Uncertain)
                    .await;
                forme.insert(t.id.clone(), f);
            }
            None => {
                tipi.insert(t.id.clone(), t.data_type.clone());
            }
        }
    }
    db.set_forme(forme).await;
    db.set_data_types(tipi).await;
    db
}

fn tag(id: &str, tipo: &str) -> TagDef {
    serde_yaml::from_str(&format!("id: {id}\ndata_type: {tipo}\n")).unwrap()
}

fn istanza(id: &str, tipo: &str) -> TagDef {
    serde_yaml::from_str(&format!("id: {id}\ntype_ref: {tipo}\n")).unwrap()
}

fn tipo_motore() -> TypeDef {
    TypeDef {
        id: "motore".into(),
        description: String::new(),
        members: vec![
            membro("marcia", "bool"),
            membro("velocita", "f32"),
            membro("ore", "u32"),
        ],
    }
}

const T: Duration = Duration::from_secs(3);

async fn giro(
    dev: &mut Finto,
    db: &TagDb,
    regs: &[RegisterMapping],
    ordine: OrdineModbus,
) -> anyhow::Result<EsitoGiro> {
    let m = prepara(db, regs).await;
    leggi_giro(
        dev,
        db,
        &m,
        ordine,
        T,
        &mut Errori::default(),
        "prova",
        &[],
        0,
        &mut Tolerance::default(),
        false,
    )
    .await
}

async fn val(db: &TagDb, id: &str) -> (TagValue, TagQuality) {
    let s = db.get(id).await.unwrap_or_else(|| panic!("{id} assente"));
    (s.value, s.quality)
}

#[tokio::test]
async fn ogni_tag_si_legge_col_suo_tipo() {
    let db = db_con(
        &[
            tag("t", "i16"),
            tag("vecchio", "float"),
            tag("f", "f32"),
            tag("allarme", "i32"),
        ],
        &[],
    )
    .await;
    let mut dev = Finto::default();
    dev.registri.insert(0, 0xFFFE); // -2 come i16
    dev.registri.insert(1, 0xFFFE); // il tag «float» storico: un u16
    dev.registri.insert(10, 0x0000); // 1.5 f32 in CDAB: parola bassa prima
    dev.registri.insert(11, 0x3FC0);
    dev.bit.insert(5, true);
    let regs = [
        mappa("t", 0, AreaModbus::Holding),
        RegisterMapping {
            scale: 0.1,
            ..mappa("vecchio", 1, AreaModbus::Holding)
        },
        mappa("f", 10, AreaModbus::Input),
        mappa("allarme", 5, AreaModbus::Coil),
    ];
    giro(&mut dev, &db, &regs, OrdineModbus::Cdab)
        .await
        .unwrap();
    assert_eq!(val(&db, "t").await.0, TagValue::Int(-2), "i16 con segno");
    assert!(
        matches!(val(&db, "vecchio").await.0, TagValue::Float(f) if (f - 65534.0 * 0.1).abs() < 1e-9),
        "nome storico: u16 × scala, come prima"
    );
    assert_eq!(val(&db, "f").await.0, TagValue::Float(1.5));
    assert_eq!(
        val(&db, "allarme").await.0,
        TagValue::Int(1),
        "coil su un intero: 0/1"
    );
}

#[tokio::test]
async fn una_struttura_si_legge_a_blocco() {
    let db = db_con(&[istanza("m1", "motore")], &[tipo_motore()]).await;
    let mut dev = Finto::default();
    dev.registri.insert(100, 1); // marcia
    dev.registri.insert(101, 0x4248); // velocita 50.0 f32 = 0x42480000
    dev.registri.insert(102, 0x0000);
    dev.registri.insert(103, 0x0001); // ore u32 = 65536 + 2
    dev.registri.insert(104, 0x0002);
    giro(
        &mut dev,
        &db,
        &[mappa("m1", 100, AreaModbus::Holding)],
        OrdineModbus::Abcd,
    )
    .await
    .unwrap();
    assert_eq!(
        val(&db, "m1.marcia").await,
        (TagValue::Bool(true), TagQuality::Good)
    );
    assert_eq!(val(&db, "m1.velocita").await.0, TagValue::Float(50.0));
    assert_eq!(val(&db, "m1.ore").await.0, TagValue::Int(65538));
}

#[tokio::test]
async fn un_registro_in_errore_non_ferma_gli_altri() {
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let mut dev = Finto::default();
    dev.registri.insert(1, 7);
    dev.eccezioni.insert(0);
    let regs = [
        mappa("a", 0, AreaModbus::Holding),
        mappa("b", 1, AreaModbus::Holding),
    ];
    db.set("a".into(), TagValue::Int(3), TagQuality::Good).await;
    giro(&mut dev, &db, &regs, OrdineModbus::Abcd)
        .await
        .expect("un'eccezione non chiude la sessione");
    assert_eq!(
        val(&db, "a").await,
        (TagValue::Int(3), TagQuality::Bad),
        "resta l'ultimo valore, Bad"
    );
    assert_eq!(val(&db, "b").await, (TagValue::Int(7), TagQuality::Good));
}

#[tokio::test]
async fn un_guasto_di_trasporto_chiude_la_sessione() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let regs = [mappa("a", 0, AreaModbus::Holding)];
    let mut dev = Finto {
        caduto: true,
        ..Default::default()
    };
    assert!(giro(&mut dev, &db, &regs, OrdineModbus::Abcd)
        .await
        .is_err());
    // Un'eccezione invece è una risposta del dispositivo: il giro va avanti.
    let mut dev = Finto::default();
    dev.eccezioni.insert(0);
    let e = giro(&mut dev, &db, &regs, OrdineModbus::Abcd)
        .await
        .unwrap();
    assert_eq!(e.risposte, 0);
    assert!(e.errore.unwrap().contains("Illegal data address"));
}

#[tokio::test]
async fn una_scrittura_su_una_foglia_tocca_solo_i_suoi_registri() {
    let db = db_con(&[istanza("m1", "motore")], &[tipo_motore()]).await;
    let mut dev = Finto::default();
    let regs = [mappa("m1", 100, AreaModbus::Holding)];
    let m = prepara(&db, &regs).await;
    scrivi(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        Duration::from_secs(1),
        ("m1".into(), Some(".velocita".into()), TagValue::Float(50.0)),
        "p",
    )
    .await
    .unwrap();
    assert_eq!(
        dev.scritture,
        vec![(101, vec![0x4248, 0x0000])],
        "solo i due registri della velocità"
    );
    assert_eq!(
        val(&db, "m1.velocita").await.0,
        TagValue::Float(50.0),
        "l'eco"
    );
}

#[tokio::test]
async fn una_scrittura_sul_tag_storico_usa_la_scala_una_volta() {
    let db = db_con(&[tag("v", "float")], &[]).await;
    let mut dev = Finto::default();
    let regs = [RegisterMapping {
        scale: 0.1,
        ..mappa("v", 3, AreaModbus::Holding)
    }];
    let m = prepara(&db, &regs).await;
    scrivi(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        Duration::from_secs(1),
        ("v".into(), None, TagValue::Float(12.3)),
        "p",
    )
    .await
    .unwrap();
    assert_eq!(dev.registri.get(&3), Some(&123));
    let (v, _) = val(&db, "v").await;
    assert!(
        matches!(v, TagValue::Float(f) if (f - 12.3).abs() < 1e-9),
        "eco 12.3, non 1.23 né 123: {v:?}"
    );
}

#[tokio::test]
async fn sulle_aree_di_sola_lettura_non_si_scrive() {
    let db = db_con(&[tag("i", "u16")], &[]).await;
    let mut dev = Finto::default();
    let m = prepara(&db, &[mappa("i", 0, AreaModbus::Input)]).await;
    scrivi(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        Duration::from_secs(1),
        ("i".into(), None, TagValue::Int(5)),
        "p",
    )
    .await
    .unwrap();
    assert!(dev.scritture.is_empty());
}

// ── Bus e dispositivi (04-10-2026) ──────────────────────────────────────────

fn disp(unit_id: u8, regs: Vec<RegisterMapping>) -> DispositivoModbus {
    DispositivoModbus {
        unit_id,
        nome: String::new(),
        modello: None,
        ordine: OrdineModbus::Abcd,
        poll_interval_ms: None,
        timeout_ms: 500,
        registers: regs,
        setup: Vec::new(),
        blocchi: Vec::new(),
    }
}

/// Fa girare una sessione per `per` (tempo virtuale) e la ferma.
async fn sessione_per(
    dev: Finto,
    db: &TagDb,
    unita: &mut [Unita],
    stato: &StatoSorgenti,
    rx: mpsc::Receiver<WriteRequest>,
    per: Duration,
) -> anyhow::Result<()> {
    let cancel = CancellationToken::new();
    let c = cancel.clone();
    let rx = Mutex::new(rx);
    let fermo = async move {
        tokio::time::sleep(per).await;
        c.cancel();
    };
    let (r, ()) = tokio::join!(
        sessione(dev, "bus", unita, db, stato, &rx, None, &cancel),
        fermo
    );
    r
}

#[tokio::test(start_paused = true)]
async fn due_dispositivi_sullo_stesso_bus_ognuno_col_suo_ordine() {
    let db = db_con(&[tag("a", "f32"), tag("b", "f32")], &[]).await;
    let mut dev = Finto::default();
    // 1.5 = 0x3FC0_0000: unità 1 in ABCD, unità 2 in CDAB, stessi indirizzi.
    dev.per_unita.insert((1, 0), 0x3FC0);
    dev.per_unita.insert((1, 1), 0x0000);
    dev.per_unita.insert((2, 0), 0x0000);
    dev.per_unita.insert((2, 1), 0x3FC0);
    let d2 = DispositivoModbus {
        ordine: OrdineModbus::Cdab,
        ..disp(2, vec![mappa("b", 0, AreaModbus::Holding)])
    };
    let mut unita = vec![
        Unita::da(&disp(1, vec![mappa("a", 0, AreaModbus::Holding)]), 1000),
        Unita::da(&d2, 1000),
    ];
    let stato = StatoSorgenti::new();
    let (_tx, rx) = mpsc::channel(4);
    sessione_per(dev, &db, &mut unita, &stato, rx, Duration::from_millis(100))
        .await
        .unwrap();
    assert_eq!(
        val(&db, "a").await,
        (TagValue::Float(1.5), TagQuality::Good)
    );
    assert_eq!(
        val(&db, "b").await,
        (TagValue::Float(1.5), TagQuality::Good)
    );
    let s = stato.istantanea();
    assert_eq!(s["bus"].dispositivi["1"].stato, Collegamento::Ok);
    assert_eq!(s["bus"].dispositivi["2"].stato, Collegamento::Ok);
}

#[tokio::test(start_paused = true)]
async fn uno_slave_muto_non_ferma_il_bus_tutti_muti_si() {
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let mut dev = Finto::default();
    dev.registri.insert(0, 7);
    dev.mute.insert(2);
    db.set("b".into(), TagValue::Int(0), TagQuality::Uncertain)
        .await;
    let mut unita = vec![
        Unita::da(&disp(1, vec![mappa("a", 0, AreaModbus::Holding)]), 1000),
        Unita::da(&disp(2, vec![mappa("b", 0, AreaModbus::Holding)]), 1000),
    ];
    let stato = StatoSorgenti::new();
    let (_tx, rx) = mpsc::channel(4);
    // Dieci giri: lo slave 2 tace sempre, la sessione regge.
    sessione_per(dev, &db, &mut unita, &stato, rx, Duration::from_secs(10))
        .await
        .expect("il bus resta su");
    assert_eq!(val(&db, "a").await, (TagValue::Int(7), TagQuality::Good));
    assert_eq!(val(&db, "b").await.1, TagQuality::Bad);
    let s = stato.istantanea();
    assert_eq!(s["bus"].dispositivi["1"].stato, Collegamento::Ok);
    assert_eq!(s["bus"].dispositivi["2"].stato, Collegamento::NonRisponde);
    assert!(s["bus"].dispositivi["2"]
        .errore
        .as_deref()
        .unwrap()
        .contains("500 ms"));

    // Tutti muti: al terzo giro la sessione esce per riconnettere.
    let mut dev = Finto::default();
    dev.mute.extend([1, 2]);
    let (_tx, rx) = mpsc::channel(4);
    let r = sessione_per(dev, &db, &mut unita, &stato, rx, Duration::from_secs(60)).await;
    assert!(r
        .unwrap_err()
        .to_string()
        .contains("nessun dispositivo risponde"));
}

#[tokio::test(start_paused = true)]
async fn ogni_dispositivo_col_suo_intervallo() {
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let dev = Finto::default();
    let veloce = DispositivoModbus {
        poll_interval_ms: Some(100),
        ..disp(1, vec![mappa("a", 0, AreaModbus::Holding)])
    };
    let mut unita = vec![
        Unita::da(&veloce, 1000),
        Unita::da(&disp(2, vec![mappa("b", 0, AreaModbus::Holding)]), 1000),
    ];
    assert_eq!(unita[0].intervallo, Duration::from_millis(100));
    assert_eq!(
        unita[1].intervallo,
        Duration::from_millis(1000),
        "vuoto = quello del bus"
    );
    let stato = StatoSorgenti::new();
    let (_tx, rx) = mpsc::channel(4);
    sessione_per(dev, &db, &mut unita, &stato, rx, Duration::from_millis(50))
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn una_scrittura_va_allo_slave_che_mappa_il_tag() {
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let dev = Finto::default();
    let mut unita = vec![
        Unita::da(&disp(1, vec![mappa("a", 0, AreaModbus::Holding)]), 60_000),
        Unita::da(&disp(5, vec![mappa("b", 9, AreaModbus::Holding)]), 60_000),
    ];
    let stato = StatoSorgenti::new();
    let (tx, rx) = mpsc::channel(4);
    tx.send(("b".into(), None, TagValue::Int(42)))
        .await
        .unwrap();
    let cancel = CancellationToken::new();
    let rx = Mutex::new(rx);
    let c = cancel.clone();
    let mut dev = dev;
    // La sessione consuma il dispositivo: si osserva l'eco nel TagDb.
    let fermo = async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        c.cancel();
    };
    dev.imposta_unita(1);
    let (r, ()) = tokio::join!(
        sessione(dev, "bus", &mut unita, &db, &stato, &rx, None, &cancel),
        fermo
    );
    r.unwrap();
    assert_eq!(
        val(&db, "b").await,
        (TagValue::Int(42), TagQuality::Good),
        "eco della scrittura"
    );
}

#[tokio::test]
async fn la_scrittura_seleziona_l_unita_giusta() {
    // Lo stesso instradamento, guardando il dispositivo finto dopo.
    let db = db_con(&[tag("b", "u16")], &[]).await;
    let mut dev = Finto::default();
    let u = Unita::da(&disp(5, vec![mappa("b", 9, AreaModbus::Holding)]), 1000);
    dev.imposta_unita(u.unit_id);
    let m = prepara(&db, &u.registri).await;
    scrivi(
        &mut dev,
        &db,
        &m,
        u.ordine,
        u.timeout,
        ("b".into(), None, TagValue::Int(42)),
        "p",
    )
    .await
    .unwrap();
    assert_eq!(dev.scritture_a, vec![5]);
    assert_eq!(dev.scritture, vec![(9, vec![42])]);
}

// ── Formato sul filo, bit, sola lettura (catalogo dei dispositivi, 04-10-2026) ──

fn con(r: RegisterMapping, f: impl FnOnce(&mut RegisterMapping)) -> RegisterMapping {
    let mut r = r;
    f(&mut r);
    r
}

#[tokio::test]
async fn formato_e_scala_portano_il_segno_e_i_decimali_in_un_f32() {
    // Il caso Pixsys: PV su un i16 con un decimale implicito, −12.5 °C.
    let db = db_con(&[tag("pv", "f32")], &[]).await;
    let mut dev = Finto::default();
    dev.registri.insert(1000, (-125i16) as u16);
    let r = con(mappa("pv", 1000, AreaModbus::Holding), |r| {
        r.formato = Some("i16".into());
        r.scale = 0.1;
    });
    giro(&mut dev, &db, &[r], OrdineModbus::Abcd).await.unwrap();
    let (v, q) = val(&db, "pv").await;
    assert!(
        matches!(v, TagValue::Float(f) if (f + 12.5).abs() < 1e-6),
        "{v:?}"
    );
    assert_eq!(q, TagQuality::Good);
}

#[tokio::test]
async fn i_bit_della_stessa_word_sono_una_lettura_sola() {
    let db = db_con(
        &[tag("a1", "bool"), tag("a2", "bool"), tag("man", "bool")],
        &[],
    )
    .await;
    let mut dev = Finto::default();
    dev.registri.insert(1004, 0b10_0000_0001); // bit 0 e bit 9
    let bit = |t: &str, b: u8| con(mappa(t, 1004, AreaModbus::Holding), |r| r.bit = Some(b));
    giro(
        &mut dev,
        &db,
        &[bit("a1", 0), bit("a2", 1), bit("man", 9)],
        OrdineModbus::Abcd,
    )
    .await
    .unwrap();
    assert_eq!(val(&db, "a1").await.0, TagValue::Bool(true));
    assert_eq!(val(&db, "a2").await.0, TagValue::Bool(false));
    assert_eq!(val(&db, "man").await.0, TagValue::Bool(true));
    assert_eq!(dev.letture, 1, "tre bit, un registro, una richiesta");
}

#[tokio::test]
async fn scrivere_un_bit_cambia_solo_quel_bit() {
    let db = db_con(&[tag("do3", "bool")], &[]).await;
    let mut dev = Finto::default();
    dev.registri.insert(20, 0b0001);
    let m = prepara(
        &db,
        &[con(mappa("do3", 20, AreaModbus::Holding), |r| {
            r.bit = Some(3)
        })],
    )
    .await;
    scrivi(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        Duration::from_secs(1),
        ("do3".into(), None, TagValue::Bool(true)),
        "p",
    )
    .await
    .unwrap();
    assert_eq!(dev.registri[&20], 0b1001, "bit 0 intatto, bit 3 acceso");
    scrivi(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        Duration::from_secs(1),
        ("do3".into(), None, TagValue::Bool(false)),
        "p",
    )
    .await
    .unwrap();
    assert_eq!(dev.registri[&20], 0b0001);
    assert_eq!(val(&db, "do3").await.0, TagValue::Bool(false), "l'eco");
}

#[tokio::test]
async fn una_scrittura_con_formato_divide_per_la_scala() {
    let db = db_con(&[tag("sp1", "f32")], &[]).await;
    let mut dev = Finto::default();
    let m = prepara(
        &db,
        &[con(mappa("sp1", 2000, AreaModbus::Holding), |r| {
            r.formato = Some("i16".into());
            r.scale = 0.1;
        })],
    )
    .await;
    scrivi(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        Duration::from_secs(1),
        ("sp1".into(), None, TagValue::Float(-5.5)),
        "p",
    )
    .await
    .unwrap();
    assert_eq!(dev.scritture, vec![(2000, vec![(-55i16) as u16])]);
}

#[tokio::test]
async fn sola_lettura_rifiuta_anche_su_holding() {
    let db = db_con(&[tag("pv", "u16")], &[]).await;
    let mut dev = Finto::default();
    let m = prepara(
        &db,
        &[con(mappa("pv", 1000, AreaModbus::Holding), |r| {
            r.sola_lettura = true
        })],
    )
    .await;
    scrivi(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        Duration::from_secs(1),
        ("pv".into(), None, TagValue::Int(1)),
        "p",
    )
    .await
    .unwrap();
    assert!(dev.scritture.is_empty());
}

#[tokio::test(start_paused = true)]
async fn una_word_muta_si_aspetta_una_volta_sola_per_giro() {
    // Sedici bit della stessa word su uno slave muto: una richiesta, non sedici.
    let tags: Vec<TagDef> = (0..16).map(|i| tag(&format!("b{i}"), "bool")).collect();
    let db = db_con(&tags, &[]).await;
    for i in 0..16 {
        db.set(
            format!("b{i}"),
            TagValue::Bool(false),
            TagQuality::Uncertain,
        )
        .await;
    }
    let mut dev = Finto::default();
    dev.mute.insert(0);
    let regs: Vec<RegisterMapping> = (0..16)
        .map(|i| {
            con(mappa(&format!("b{i}"), 10, AreaModbus::Holding), |r| {
                r.bit = Some(i)
            })
        })
        .collect();
    let prima = tokio::time::Instant::now();
    let e = giro(&mut dev, &db, &regs, OrdineModbus::Abcd)
        .await
        .unwrap();
    assert_eq!(e.risposte, 0);
    assert_eq!(dev.letture, 1, "una sola richiesta per la word muta");
    assert!(
        prima.elapsed() < Duration::from_secs(4),
        "un timeout, non sedici: {:?}",
        prima.elapsed()
    );
    assert_eq!(val(&db, "b15").await.1, TagQuality::Bad);
}

/// Tipi annidati dal catalogo (04-10-2026): `io.ingressi.di1` è un bit della word
/// 1000, `io.ingressi.ai1` un i16 × 0.1, su un'istanza il cui tipo ha un membro
/// che è a sua volta un tipo.
#[tokio::test]
async fn le_foglie_annidate_si_leggono_come_le_altre() {
    let ingressi = TypeDef {
        id: "m__ingressi".into(),
        description: String::new(),
        members: vec![membro("di1", "bool"), membro("ai1", "f32")],
    };
    let top: TypeDef =
        serde_yaml::from_str("id: m\nmembers:\n  - {name: ingressi, type_ref: m__ingressi}\n")
            .unwrap();
    let db = db_con(&[istanza("io", "m")], &[top, ingressi]).await;
    let mut dev = Finto::default();
    dev.registri.insert(1000, 0b1);
    dev.registri.insert(1001, (-125i16) as u16);
    let regs = [
        con(mappa("io.ingressi.di1", 1000, AreaModbus::Holding), |r| {
            r.bit = Some(0)
        }),
        con(mappa("io.ingressi.ai1", 1001, AreaModbus::Holding), |r| {
            r.formato = Some("i16".into());
            r.scale = 0.1;
        }),
    ];
    giro(&mut dev, &db, &regs, OrdineModbus::Abcd)
        .await
        .unwrap();
    assert_eq!(
        val(&db, "io.ingressi.di1").await,
        (TagValue::Bool(true), TagQuality::Good)
    );
    let (v, q) = val(&db, "io.ingressi.ai1").await;
    assert!(
        matches!(v, TagValue::Float(f) if (f + 12.5).abs() < 1e-6),
        "{v:?}"
    );
    assert_eq!(q, TagQuality::Good);
}

// ── Il configuratore dei moduli (25-10-2026) ───────────────────────────────

fn param(
    nome: &str,
    indirizzo: u16,
    valore: i64,
    scrittura: Option<u16>,
) -> hmi_core::ParametroSetup {
    hmi_core::ParametroSetup {
        nome: nome.into(),
        indirizzo,
        valore,
        indirizzo_scrittura: scrittura,
    }
}

/// Il caso del 5AD del 04-10-2026: AI1 uscito di fabbrica «disabilitato» (0) e
/// voluto PTC1K (12); AI2 già NTC10K (11) come il progetto; AI3 che il modulo
/// non lascia leggere; la compatibilità già a posto. Si scrive **solo** AI1, e
/// nell'area a salvataggio ritardato (4021), non in quella che si legge.
#[tokio::test(start_paused = true)]
async fn il_setup_scrive_solo_le_differenze_e_nell_area_ritardata() {
    let mut dev = Finto::default();
    dev.registri.insert(2021, 0);
    dev.registri.insert(2022, 11);
    dev.registri.insert(3, 1);
    dev.eccezioni.insert(2023);
    let mut d = disp(1, vec![]);
    d.setup = vec![
        param("tipo_sensore_ai1", 2021, 12, Some(4021)),
        param("tipo_sensore_ai2", 2022, 11, Some(4022)),
        param("tipo_sensore_ai3", 2023, 11, Some(4023)),
        param("compatibilita_mcm260", 3, 1, None),
    ];
    let u = Unita::da(&d, 1000);
    assert!(
        applica_setup(&mut dev, &u, "bus").await.unwrap(),
        "fatto, anche col parametro che non si legge"
    );
    assert_eq!(dev.scritture, vec![(4021, vec![12])]);
}

/// Una volta per sessione: al secondo giro il setup non si rilegge né si
/// riscrive. E un dispositivo che non risponde lo rimanda al giro dopo.
#[tokio::test(start_paused = true)]
async fn il_setup_si_applica_una_volta_per_sessione() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let stato = StatoSorgenti::new();
    let mut dev = Finto::default();
    dev.registri.insert(0, 7);
    dev.registri.insert(2021, 0);
    let mut d = disp(1, vec![mappa("a", 0, AreaModbus::Holding)]);
    d.setup = vec![param("tipo_sensore_ai1", 2021, 12, None)];
    let mut u = Unita::da(&d, 1000);
    giro_unita(&mut dev, &db, &mut u, &stato, "bus")
        .await
        .unwrap();
    giro_unita(&mut dev, &db, &mut u, &stato, "bus")
        .await
        .unwrap();
    assert_eq!(
        dev.scritture,
        vec![(2021, vec![12])],
        "una scrittura sola in due giri"
    );

    let mut muto = Finto::default();
    muto.mute.insert(1);
    muto.imposta_unita(1); // come fa `giro_unita` prima del setup
    let mut u2 = Unita::da(&disp(1, vec![]), 1000);
    u2.setup = vec![param("x", 10, 1, None)];
    assert!(
        !applica_setup(&mut muto, &u2, "bus").await.unwrap(),
        "senza risposta si riprova"
    );
}

// ── «Applica ora» (17-12-2026, plan
//    docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 2)

/// The outcome of each parameter: the same reads and writes as the setup of
/// the session, plus what happened. The write goes to the delayed area.
#[tokio::test(start_paused = true)]
async fn the_setup_says_the_outcome_of_each_parameter() {
    let mut dev = Finto::default();
    dev.per_unita.insert((4, 2021), 0);
    dev.per_unita.insert((4, 2022), 11);
    dev.eccezioni.insert(2023);
    dev.per_unita.insert((4, 30), 1);
    dev.scritture_rifiutate.insert(30);
    let setup = vec![
        param("ai1", 2021, 12, Some(4021)),
        param("ai2", 2022, 11, Some(4022)),
        param("ai3", 2023, 11, Some(4023)),
        param("filtro", 30, 9, None),
    ];
    let esiti = setup_con_esiti(&mut dev, 4, Duration::from_millis(100), &setup, "bus")
        .await
        .unwrap();
    let outcomes: Vec<_> = esiti
        .iter()
        .map(|e| (e.nome.as_str(), e.outcome.clone()))
        .collect();
    assert_eq!(
        outcomes[0],
        (
            "ai1",
            EsitoParametro::Written {
                old: Some(0),
                new: 12
            }
        )
    );
    assert_eq!(
        outcomes[1],
        ("ai2", EsitoParametro::Unchanged { value: 11 })
    );
    assert!(
        matches!(&outcomes[2].1, EsitoParametro::Refused { error } if error.contains("Illegal data address")),
        "{:?}",
        outcomes[2]
    );
    assert!(
        matches!(&outcomes[3].1, EsitoParametro::Refused { error } if error.contains("Illegal data value")),
        "{:?}",
        outcomes[3]
    );
    assert_eq!(dev.scritture, vec![(4021, vec![12])]);
    assert_eq!(
        dev.scritture_a,
        vec![4],
        "the unit of the request, not the last one selected"
    );
    // The JSON the IDE reads.
    let json = serde_json::to_value(&esiti).unwrap();
    assert_eq!(
        json[0],
        serde_json::json!({"nome": "ai1", "outcome": "written", "old": 0, "new": 12})
    );
    assert_eq!(
        json[1],
        serde_json::json!({"nome": "ai2", "outcome": "unchanged", "value": 11})
    );
    assert_eq!(json[2]["outcome"], "refused");
}

/// A silent module: one timeout, then the rest is not tried. All are «no
/// answer», nothing is written, and the round setup tries again later.
#[tokio::test(start_paused = true)]
async fn a_silent_module_gets_no_answer_for_each_parameter() {
    let mut dev = Finto::default();
    dev.mute.insert(2);
    let setup = vec![param("a", 10, 1, None), param("b", 11, 2, None)];
    let esiti = setup_con_esiti(&mut dev, 2, Duration::from_millis(100), &setup, "bus")
        .await
        .unwrap();
    assert_eq!(esiti.len(), 2);
    assert!(esiti.iter().all(|e| e.outcome == EsitoParametro::NoAnswer));
    assert_eq!(dev.letture, 1, "one timeout is enough");
    assert!(dev.scritture.is_empty());
}

/// «Applica ora» goes into the running session, between two rounds, and the
/// session goes on: a later round still reads.
#[tokio::test(start_paused = true)]
async fn the_setup_goes_through_the_running_session() {
    use crate::test_read::Job;
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let mut dev = Finto::default();
    dev.per_unita.insert((1, 0), 7);
    dev.per_unita.insert((3, 2021), 0);
    let mut unita = vec![Unita::da(
        &disp(1, vec![mappa("a", 0, AreaModbus::Holding)]),
        1_000,
    )];
    let stato = StatoSorgenti::new();
    let (_wtx, wrx) = mpsc::channel(4);
    let wrx = Mutex::new(wrx);
    let (ttx, trx) = mpsc::channel::<Job>(4);
    let trx = Mutex::new(trx);
    let cancel = CancellationToken::new();
    let c = cancel.clone();
    let ask = async move {
        let (reply, answer) = tokio::sync::oneshot::channel();
        ttx.send(Job::Setup {
            unit_id: 3,
            timeout: Duration::from_millis(100),
            parametri: vec![param("ai1", 2021, 12, Some(4021))],
            reply,
        })
        .await
        .unwrap();
        let out = answer.await.unwrap().unwrap();
        // A few rounds after the job: the session is still alive.
        tokio::time::sleep(Duration::from_secs(3)).await;
        c.cancel();
        out
    };
    let (r, out) = tokio::join!(
        sessione(
            dev,
            "bus",
            &mut unita,
            &db,
            &stato,
            &wrx,
            Some(&trx),
            &cancel
        ),
        ask
    );
    r.unwrap();
    assert_eq!(
        out,
        vec![EsitoSetup {
            nome: "ai1".into(),
            outcome: EsitoParametro::Written {
                old: Some(0),
                new: 12
            }
        }]
    );
    assert_eq!(db.get("a").await.unwrap().value, TagValue::Int(7));
}

/// A transport fault during the setup ends the session (it reconnects), and
/// the IDE gets the reason.
#[tokio::test(start_paused = true)]
async fn a_transport_fault_in_the_setup_ends_the_session() {
    use crate::test_read::Job;
    let db = db_con(&[], &[]).await;
    let dev = Finto {
        caduto: true,
        ..Default::default()
    };
    let mut unita: Vec<Unita> = Vec::new();
    let stato = StatoSorgenti::new();
    let (_wtx, wrx) = mpsc::channel(4);
    let wrx = Mutex::new(wrx);
    let (ttx, trx) = mpsc::channel::<Job>(4);
    let trx = Mutex::new(trx);
    let cancel = CancellationToken::new();
    let (reply, answer) = tokio::sync::oneshot::channel();
    ttx.send(Job::Setup {
        unit_id: 1,
        timeout: Duration::from_millis(100),
        parametri: vec![param("x", 1, 1, None)],
        reply,
    })
    .await
    .unwrap();
    let r = sessione(
        dev,
        "bus",
        &mut unita,
        &db,
        &stato,
        &wrx,
        Some(&trx),
        &cancel,
    )
    .await;
    let e = r.unwrap_err().to_string();
    assert!(e.starts_with("setup del modulo:"), "{e}");
    assert!(answer.await.unwrap().is_err());
}

/// A value that does not fit one register is refused, not written wrapped:
/// 70000 as u16 would be 4464. An s16 value goes as its two's complement.
#[tokio::test(start_paused = true)]
async fn a_value_out_of_one_register_is_refused_and_not_written() {
    let mut dev = Finto::default();
    dev.per_unita.insert((1, 10), 0);
    dev.per_unita.insert((1, 11), 0);
    dev.per_unita.insert((1, 12), 0);
    let setup = vec![
        param("troppo", 10, 70_000, None),
        param("negativo", 11, -40_000, None),
        param("s16", 12, -5, None),
    ];
    let esiti = setup_con_esiti(&mut dev, 1, Duration::from_millis(100), &setup, "bus")
        .await
        .unwrap();
    assert!(
        matches!(&esiti[0].outcome, EsitoParametro::Refused { error } if error.contains("70000")),
        "{:?}",
        esiti[0]
    );
    assert!(matches!(&esiti[1].outcome, EsitoParametro::Refused { .. }));
    assert_eq!(
        esiti[2].outcome,
        EsitoParametro::Written {
            old: Some(0),
            new: 65531
        }
    );
    assert_eq!(dev.scritture, vec![(12, vec![65531])]);
}

/// A request that stopped waiting before its turn (its time ran out behind
/// a slow round, or the IDE went away) is not done: a setup written late is
/// a write the user was told did not happen.
#[tokio::test(start_paused = true)]
async fn a_job_given_up_before_its_turn_is_not_done() {
    use crate::test_read::Job;
    let mut dev = Finto::default();
    dev.per_unita.insert((1, 10), 0);
    let (reply, answer) = tokio::sync::oneshot::channel();
    drop(answer);
    let job = Job::Setup {
        unit_id: 1,
        timeout: Duration::from_millis(100),
        parametri: vec![param("a", 10, 5, None)],
        reply,
    };
    assert_eq!(job.serve(&mut dev, "bus").await, None);
    assert_eq!(dev.letture, 0);
    assert!(dev.scritture.is_empty());
}

/// One write of the IDE per line: the second waits for the first to end.
#[test]
fn a_line_takes_one_write_at_a_time() {
    let first = crate::test_read::reserve("rtu:/dev/test-reserve").unwrap();
    assert!(crate::test_read::reserve("rtu:/dev/test-reserve").is_none());
    assert!(crate::test_read::reserve("rtu:/dev/test-other").is_some());
    drop(first);
    assert!(crate::test_read::reserve("rtu:/dev/test-reserve").is_some());
}

// ── The commissioning (17-12-2026, plan
//    docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 4)

/// The recipe the IDE compiles for the 2000.35.021: identity 40001 = 7, then
/// address (40003), baud code (40005), parity code (40006), and 0xC1C0 in
/// COMMAND (40252). The module answers now at `attuale`, 9600 8N1.
fn ricetta(attuale: u8, nuovo: u8) -> crate::messa_in_servizio::Ricetta {
    serde_json::from_value(serde_json::json!({
        "modo": "dip_1_0",
        "attuale": {"unit_id": attuale, "seriale": {"baud_rate": 9600, "parity": "N", "data_bits": 8, "stop_bits": 1}},
        "identita": {"nome": "id_macchina", "indirizzo": 0, "area": "holding", "valore": 7},
        "scritture": [
            {"nome": "indirizzo_modbus", "indirizzo": 2, "valore": nuovo},
            {"nome": "baudrate", "indirizzo": 4, "valore": 3},
            {"nome": "parita", "indirizzo": 5, "valore": 0},
        ],
        "salva": [{"nome": "comando", "indirizzo": 251, "valore": 49600}],
        "effetto": "riaccensione",
        "nuovo": {"unit_id": nuovo, "seriale": {"baud_rate": 9600, "parity": "N", "data_bits": 8, "stop_bits": 1}},
    }))
    .unwrap()
}

/// A 2000.35.021 at address `unit`: identity 7, the bench values.
fn analizzatore(unit: u8) -> Finto {
    let mut dev = Finto::default();
    for (a, v) in [(0, 7), (1, 34), (2, 1), (3, 1), (4, 3), (5, 0)] {
        dev.per_unita.insert((unit, a), v);
    }
    dev
}

fn outcomes(
    steps: &[crate::messa_in_servizio::EsitoPasso],
) -> Vec<(&str, crate::messa_in_servizio::EsitoOp)> {
    steps
        .iter()
        .map(|s| (s.nome.as_str(), s.outcome.clone()))
        .collect()
}

/// The writes go one register at a time (FC06), in the order of the recipe,
/// to the current address: 40003, 40005, 40006, then the save. Register 3
/// (40004, between address and baud) is never written.
#[tokio::test(start_paused = true)]
async fn the_commissioning_writes_one_register_at_a_time_in_order() {
    use crate::messa_in_servizio::{completed, esegui, EsitoOp, Passo};
    let mut dev = analizzatore(1);
    let (steps, fault) = esegui(&mut dev, &ricetta(1, 5), Duration::from_millis(100), "bus").await;
    assert!(fault.is_none());
    assert!(completed(&steps), "{steps:?}");
    assert_eq!(
        dev.scritture,
        vec![(2, vec![5]), (4, vec![3]), (5, vec![0]), (251, vec![49600])],
        "one FC06 each, in order"
    );
    assert!(
        dev.scritture.iter().all(|(a, _)| *a != 3),
        "40004 never written"
    );
    assert_eq!(
        dev.scritture_a,
        vec![1, 1, 1, 1],
        "all to the current address"
    );
    assert_eq!(
        steps.iter().map(|s| s.step).collect::<Vec<_>>(),
        vec![
            Passo::Identity,
            Passo::Write,
            Passo::Write,
            Passo::Write,
            Passo::Save
        ]
    );
    assert_eq!(steps[0].outcome, EsitoOp::Done { value: 7 });
    assert_eq!(steps[4].outcome, EsitoOp::Done { value: 49600 });
}

/// A write that gets no answer stops the sequence: the save is not sent, and
/// the steps after it say «not done».
#[tokio::test(start_paused = true)]
async fn a_write_that_times_out_stops_the_commissioning() {
    use crate::messa_in_servizio::{completed, esegui, EsitoOp};
    let mut dev = analizzatore(1);
    dev.scritture_mute.insert(4);
    let (steps, fault) = esegui(&mut dev, &ricetta(1, 5), Duration::from_millis(100), "bus").await;
    assert!(fault.is_none(), "a timeout is not a transport fault");
    assert!(!completed(&steps));
    assert_eq!(
        outcomes(&steps),
        vec![
            ("id_macchina", EsitoOp::Done { value: 7 }),
            ("indirizzo_modbus", EsitoOp::Done { value: 5 }),
            ("baudrate", EsitoOp::NoAnswer),
            ("parita", EsitoOp::NotDone),
            ("comando", EsitoOp::NotDone),
        ]
    );
    assert_eq!(
        dev.scritture,
        vec![(2, vec![5])],
        "no save after a lost write"
    );
}

/// A write the module refuses stops the sequence too.
#[tokio::test(start_paused = true)]
async fn a_refused_write_stops_the_commissioning() {
    use crate::messa_in_servizio::{esegui, EsitoOp};
    let mut dev = analizzatore(1);
    dev.scritture_rifiutate.insert(5);
    let (steps, _) = esegui(&mut dev, &ricetta(1, 5), Duration::from_millis(100), "bus").await;
    assert!(matches!(&steps[3].outcome, EsitoOp::Refused { error } if error.contains("Illegal")));
    assert_eq!(steps[4].outcome, EsitoOp::NotDone);
    assert!(dev.scritture.iter().all(|(a, _)| *a != 251));
}

/// The IDE stops waiting in the middle (its time ran out): the sequence
/// stops before the next step, and the save is not sent.
#[tokio::test(start_paused = true)]
async fn a_commissioning_the_ide_gave_up_stops_before_the_save() {
    use crate::messa_in_servizio::{esegui_finche, EsitoOp};
    let mut dev = analizzatore(1);
    let asked = std::cell::Cell::new(0);
    // Identity and the address write go; then the IDE is gone.
    let given_up = || {
        asked.set(asked.get() + 1);
        asked.get() > 2
    };
    let (steps, fault) = esegui_finche(
        &mut dev,
        &ricetta(1, 5),
        Duration::from_millis(100),
        "bus",
        given_up,
    )
    .await;
    assert!(fault.is_none());
    assert_eq!(
        outcomes(&steps),
        vec![
            ("id_macchina", EsitoOp::Done { value: 7 }),
            ("indirizzo_modbus", EsitoOp::Done { value: 5 }),
            ("baudrate", EsitoOp::NotDone),
            ("parita", EsitoOp::NotDone),
            ("comando", EsitoOp::NotDone),
        ]
    );
    assert_eq!(
        dev.scritture,
        vec![(2, vec![5])],
        "no save after the IDE left"
    );
}

/// Another model answers (identity 8, not 7): nothing is written.
#[tokio::test(start_paused = true)]
async fn another_model_at_the_address_is_not_written() {
    use crate::messa_in_servizio::{esegui, EsitoOp};
    let mut dev = analizzatore(1);
    dev.per_unita.insert((1, 0), 8);
    let (steps, fault) = esegui(&mut dev, &ricetta(1, 5), Duration::from_millis(100), "bus").await;
    assert!(fault.is_none());
    assert_eq!(
        steps[0].outcome,
        EsitoOp::Mismatch {
            expected: 7,
            value: 8
        }
    );
    assert!(steps[1..].iter().all(|s| s.outcome == EsitoOp::NotDone));
    assert!(dev.scritture.is_empty());
}

/// Nobody answers at the current address (the dips are not in setup): the
/// identity read times out and nothing is written.
#[tokio::test(start_paused = true)]
async fn a_silent_address_gets_no_write() {
    use crate::messa_in_servizio::{esegui, EsitoOp};
    let mut dev = analizzatore(1);
    dev.mute.insert(1);
    let (steps, _) = esegui(&mut dev, &ricetta(1, 5), Duration::from_millis(100), "bus").await;
    assert_eq!(steps[0].outcome, EsitoOp::NoAnswer);
    assert!(dev.scritture.is_empty());
}

/// The commissioning goes into the running session, between two rounds, at
/// the current address; the session goes on and still reads its devices.
#[tokio::test(start_paused = true)]
async fn the_commissioning_goes_through_the_running_session() {
    use crate::messa_in_servizio::{completed, EsitoPasso};
    use crate::test_read::Job;
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let mut dev = analizzatore(1);
    dev.per_unita.insert((3, 0), 42);
    let mut unita = vec![Unita::da(
        &disp(3, vec![mappa("a", 0, AreaModbus::Holding)]),
        1_000,
    )];
    let stato = StatoSorgenti::new();
    let (_wtx, wrx) = mpsc::channel(4);
    let wrx = Mutex::new(wrx);
    let (ttx, trx) = mpsc::channel::<Job>(4);
    let trx = Mutex::new(trx);
    let cancel = CancellationToken::new();
    let c = cancel.clone();
    let ask = async move {
        let (reply, answer) = tokio::sync::oneshot::channel();
        ttx.send(Job::Ops {
            ricetta: ricetta(1, 5),
            timeout: Duration::from_millis(100),
            reply,
        })
        .await
        .unwrap();
        let out: Vec<EsitoPasso> = answer.await.unwrap().unwrap();
        tokio::time::sleep(Duration::from_secs(3)).await;
        c.cancel();
        out
    };
    let (r, out) = tokio::join!(
        sessione(
            dev,
            "bus",
            &mut unita,
            &db,
            &stato,
            &wrx,
            Some(&trx),
            &cancel
        ),
        ask
    );
    r.unwrap();
    assert!(completed(&out), "{out:?}");
    assert_eq!(db.get("a").await.unwrap().value, TagValue::Int(42));
}

/// A bus runs on the port at the serial of the recipe: the job goes into its
/// session (here a fake one that serves the registered queue).
#[tokio::test]
async fn at_the_bus_serial_the_commissioning_uses_the_running_bus() {
    use crate::messa_in_servizio::{commission_rtu, completed, Commission};
    let cfg: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
        "id": "bus_same_serial", "device": "/dev/sws-test-same-serial", "baud_rate": 9600,
        "devices": [{"unit_id": 1, "nome": "analizzatore"}],
    }))
    .unwrap();
    let registration = crate::test_read::register_rtu(&cfg);
    let serve = async {
        let job = registration.rx.lock().await.recv().await.unwrap();
        let mut dev = analizzatore(1);
        assert_eq!(job.serve(&mut dev, "bus").await, None);
        dev
    };
    let req = Commission {
        ricetta: ricetta(1, 5),
        dispositivo: Some("analizzatore".into()),
        timeout_ms: 100,
    };
    let (out, dev) = tokio::join!(commission_rtu(&cfg, req), serve);
    let steps = out.unwrap();
    assert!(completed(&steps), "{steps:?}");
    assert_eq!(dev.scritture.len(), 4);
}

/// A transport fault in the middle: the IDE gets the steps done so far (the
/// writes that reached the module), and the session ends to reconnect.
#[tokio::test(start_paused = true)]
async fn a_transport_fault_in_the_commissioning_ends_the_session() {
    use crate::messa_in_servizio::EsitoOp;
    use crate::test_read::Job;
    let db = db_con(&[], &[]).await;
    let dev = Finto {
        caduto: true,
        ..analizzatore(1)
    };
    let mut unita: Vec<Unita> = Vec::new();
    let stato = StatoSorgenti::new();
    let (_wtx, wrx) = mpsc::channel(4);
    let wrx = Mutex::new(wrx);
    let (ttx, trx) = mpsc::channel::<Job>(4);
    let trx = Mutex::new(trx);
    let cancel = CancellationToken::new();
    let (reply, answer) = tokio::sync::oneshot::channel();
    ttx.send(Job::Ops {
        ricetta: ricetta(1, 5),
        timeout: Duration::from_millis(100),
        reply,
    })
    .await
    .unwrap();
    let r = sessione(
        dev,
        "bus",
        &mut unita,
        &db,
        &stato,
        &wrx,
        Some(&trx),
        &cancel,
    )
    .await;
    let e = r.unwrap_err().to_string();
    assert!(e.starts_with("messa in servizio:"), "{e}");
    let steps = answer.await.unwrap().unwrap();
    assert!(matches!(steps[0].outcome, EsitoOp::ConnectionLost { .. }));
    assert!(steps[1..].iter().all(|s| s.outcome == EsitoOp::NotDone));
}

// ── Blocchi, plausibilità, testi, diagnostica (01-11-2026, piano
//    docs/archive/2026-11-01-inverter-solarman.md, fase 3) ───────────────────

fn blocco(da: u16, a: u16, ogni: u32) -> BloccoModbus {
    BloccoModbus {
        area: AreaModbus::Holding,
        da,
        a,
        ogni,
    }
}

async fn giro_con_blocchi(
    dev: &mut Finto,
    db: &TagDb,
    regs: &[RegisterMapping],
    blocchi: &[BloccoModbus],
    n: u64,
) -> EsitoGiro {
    let m = prepara(db, regs).await;
    leggi_giro(
        dev,
        db,
        &m,
        OrdineModbus::Abcd,
        T,
        &mut Errori::default(),
        "prova",
        blocchi,
        n,
        &mut Tolerance::default(),
        false,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn le_mappature_dentro_un_blocco_costano_una_richiesta() {
    let db = db_con(
        &[tag("soc", "u16"), tag("v", "u16"), tag("fuori", "u16")],
        &[],
    )
    .await;
    let mut dev = Finto::default();
    dev.registri.insert(0x0210, 17);
    dev.registri.insert(0x020E, 489);
    dev.registri.insert(0x0300, 5);
    let regs = [
        mappa("soc", 0x0210, AreaModbus::Holding),
        mappa("v", 0x020E, AreaModbus::Holding),
        mappa("fuori", 0x0300, AreaModbus::Holding),
    ];
    let esito = giro_con_blocchi(&mut dev, &db, &regs, &[blocco(0x0200, 0x0255, 1)], 0).await;
    assert_eq!(
        dev.letture, 2,
        "il blocco più la mappatura che ne sta fuori"
    );
    assert_eq!(esito.risposte, 3);
    assert_eq!(val(&db, "soc").await, (TagValue::Int(17), TagQuality::Good));
    assert_eq!(val(&db, "v").await, (TagValue::Int(489), TagQuality::Good));
    assert_eq!(
        val(&db, "fuori").await,
        (TagValue::Int(5), TagQuality::Good)
    );
}

#[tokio::test]
async fn un_blocco_lento_si_legge_un_giro_su_n() {
    let db = db_con(&[tag("e", "u16")], &[]).await;
    let mut dev = Finto::default();
    dev.registri.insert(0x10B0, 1);
    let regs = [mappa("e", 0x10B0, AreaModbus::Holding)];
    let b = [blocco(0x10B0, 0x10BC, 6)];
    let primo = giro_con_blocchi(&mut dev, &db, &regs, &b, 0).await;
    assert_eq!((dev.letture, primo.chieste), (1, 1));
    dev.registri.insert(0x10B0, 2);
    let secondo = giro_con_blocchi(&mut dev, &db, &regs, &b, 1).await;
    assert_eq!(
        (dev.letture, secondo.chieste, secondo.risposte),
        (1, 0, 0),
        "il giro 1 non tocca al blocco"
    );
    assert_eq!(
        val(&db, "e").await,
        (TagValue::Int(1), TagQuality::Good),
        "resta il valore di prima, buono"
    );
    giro_con_blocchi(&mut dev, &db, &regs, &b, 6).await;
    assert_eq!(val(&db, "e").await, (TagValue::Int(2), TagQuality::Good));
}

#[tokio::test]
async fn un_blocco_che_risponde_con_un_eccezione_marca_bad_i_suoi_tag() {
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    db.set("a".into(), TagValue::Int(0), TagQuality::Good).await;
    let mut dev = Finto::default();
    dev.eccezioni.insert(0x0200);
    dev.registri.insert(0x0400, 3);
    let regs = [
        mappa("a", 0x0201, AreaModbus::Holding),
        mappa("b", 0x0400, AreaModbus::Holding),
    ];
    let esito = giro_con_blocchi(&mut dev, &db, &regs, &[blocco(0x0200, 0x0210, 1)], 0).await;
    assert_eq!(val(&db, "a").await.1, TagQuality::Bad);
    assert_eq!(val(&db, "b").await, (TagValue::Int(3), TagQuality::Good));
    assert_eq!(esito.risposte, 1);
}

#[tokio::test]
async fn fuori_dai_limiti_e_bad_e_si_conta() {
    let db = db_con(&[tag("buck", "f32"), tag("soc", "f32")], &[]).await;
    // Come nel runtime, dove ogni tag dichiarato parte col suo valore iniziale.
    db.set("buck".into(), TagValue::Float(0.0), TagQuality::Uncertain)
        .await;
    let mut dev = Finto::default();
    dev.registri.insert(0x022F, 65100); // 651 A: impossibile
    dev.registri.insert(0x0210, 17);
    let regs = [
        RegisterMapping {
            formato: Some("u16".into()),
            scale: 0.01,
            max: Some(100.0),
            ..mappa("buck", 0x022F, AreaModbus::Holding)
        },
        RegisterMapping {
            formato: Some("u16".into()),
            min: Some(0.0),
            max: Some(100.0),
            ..mappa("soc", 0x0210, AreaModbus::Holding)
        },
    ];
    let esito = giro_con_blocchi(&mut dev, &db, &regs, &[], 0).await;
    assert_eq!(val(&db, "buck").await.1, TagQuality::Bad);
    assert_eq!(
        val(&db, "soc").await,
        (TagValue::Float(17.0), TagQuality::Good)
    );
    assert_eq!(esito.diagnostica.non_plausibili, 1);
}

#[tokio::test]
async fn un_enum_e_una_maschera_di_bit_diventano_testo() {
    let db = db_con(
        &[
            tag("stato", "string"),
            tag("guasti", "string"),
            tag("nessuno", "string"),
        ],
        &[],
    )
    .await;
    let mut dev = Finto::default();
    dev.registri.insert(0x0200, 2);
    dev.registri.insert(0x0201, 0b101);
    let stati = TestiRegistro {
        modo: ModoTesti::Valore,
        voci: [(0, "Stand-by".into()), (2, "Normal".into())].into(),
    };
    let bit = TestiRegistro {
        modo: ModoTesti::Bit,
        voci: [(0, "ID01 Grid Over Voltage".into()), (2, "ID03".into())].into(),
    };
    let regs = [
        RegisterMapping {
            formato: Some("u16".into()),
            testi: Some(stati),
            ..mappa("stato", 0x0200, AreaModbus::Holding)
        },
        RegisterMapping {
            formato: Some("u16".into()),
            testi: Some(bit.clone()),
            ..mappa("guasti", 0x0201, AreaModbus::Holding)
        },
        RegisterMapping {
            formato: Some("u16".into()),
            testi: Some(bit),
            ..mappa("nessuno", 0x0202, AreaModbus::Holding)
        },
    ];
    giro_con_blocchi(&mut dev, &db, &regs, &[], 0).await;
    assert_eq!(val(&db, "stato").await.0, TagValue::Str("Normal".into()));
    assert_eq!(
        val(&db, "guasti").await.0,
        TagValue::Str("ID01 Grid Over Voltage; ID03".into())
    );
    assert_eq!(
        val(&db, "nessuno").await.0,
        TagValue::Str(String::new()),
        "nessun bit acceso = nessun guasto"
    );
}

#[tokio::test(start_paused = true)]
async fn la_diagnostica_si_pubblica_solo_se_chiesta() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let mut dev = Finto::default();
    dev.registri.insert(0, 500);
    let regs = vec![RegisterMapping {
        max: Some(100.0),
        ..mappa("a", 0, AreaModbus::Holding)
    }];
    let mut unita = vec![Unita {
        pubblica_diagnostica: true,
        ..Unita::da(&disp(1, regs.clone()), 1000)
    }];
    let stato = StatoSorgenti::new();
    let (_tx, rx) = mpsc::channel(4);
    sessione_per(
        dev,
        &db,
        &mut unita,
        &stato,
        rx,
        Duration::from_millis(2500),
    )
    .await
    .unwrap();
    let [timeout, rotte, plausibili] = tag_diagnostica("bus");
    assert_eq!(
        val(&db, &plausibili).await.0,
        TagValue::Int(3),
        "tre giri in 2,5 s"
    );
    assert_eq!(val(&db, &timeout).await.0, TagValue::Int(0));
    assert_eq!(val(&db, &rotte).await.0, TagValue::Int(0));

    let db2 = db_con(&[tag("a", "u16")], &[]).await;
    let mut unita = vec![Unita::da(&disp(1, regs), 1000)];
    let (_tx, rx) = mpsc::channel(4);
    sessione_per(
        Finto::default(),
        &db2,
        &mut unita,
        &stato,
        rx,
        Duration::from_millis(100),
    )
    .await
    .unwrap();
    assert!(db2.get(&tag_diagnostica("bus")[0]).await.is_none());
}

/// Una risposta persa non è un'assenza (07-11-2026): la chiavetta Solarman
/// dell'inverter di casa ne perde una ogni minuto o due. Si dice al terzo
/// giro muto di fila, una volta; la risposta dopo la toglie senza rumore se
/// non era stata detta.
#[tokio::test(start_paused = true)]
async fn un_silenzio_si_dice_al_terzo_giro_e_una_volta() {
    let mut e = Errori::default();
    assert!(!e.silenzio("blocco@512"));
    assert_eq!(
        e.risposta("blocco@512"),
        None,
        "un giro muto e poi la risposta: niente da dire"
    );
    assert!(!e.silenzio("blocco@512"));
    assert!(!e.silenzio("blocco@512"));
    assert!(e.silenzio("blocco@512"), "il terzo di fila si dice");
    assert!(!e.silenzio("blocco@512"), "e non si ripete");
    tokio::time::advance(Duration::from_secs(40)).await;
    assert_eq!(e.risposta("blocco@512"), Some(Duration::from_secs(40)));
}

/// Il dispositivo assente: lo stato lo dice al terzo giro, non al primo (niente
/// spia che lampeggia); dopo cinque minuti si interroga ogni minuto; alla
/// risposta torna Ok e al suo ritmo.
#[tokio::test(start_paused = true)]
async fn un_dispositivo_assente_si_dice_tardi_e_si_interroga_di_rado() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let stato = StatoSorgenti::new();
    stato.registra("bus", ["1".into()]);
    let mut dev = Finto::default();
    dev.registri.insert(0, 7);
    dev.mute.insert(1);
    let mut u = Unita::da(&disp(1, vec![mappa("a", 0, AreaModbus::Holding)]), 1000);
    for _ in 0..2 {
        giro_unita(&mut dev, &db, &mut u, &stato, "bus")
            .await
            .unwrap();
    }
    assert_ne!(
        stato.istantanea()["bus"].dispositivi["1"].stato,
        Collegamento::NonRisponde
    );
    giro_unita(&mut dev, &db, &mut u, &stato, "bus")
        .await
        .unwrap();
    assert_eq!(
        stato.istantanea()["bus"].dispositivi["1"].stato,
        Collegamento::NonRisponde
    );
    assert_eq!(u.intervallo_adesso(), Duration::from_millis(1000));
    tokio::time::advance(ASSENZA_LUNGA).await;
    assert_eq!(u.intervallo_adesso(), INTERVALLO_ASSENTE);
    dev.mute.clear();
    giro_unita(&mut dev, &db, &mut u, &stato, "bus")
        .await
        .unwrap();
    assert_eq!(
        stato.istantanea()["bus"].dispositivi["1"].stato,
        Collegamento::Ok
    );
    assert!(!u.assente());
    assert_eq!(u.intervallo_adesso(), Duration::from_millis(1000));
}

#[test]
fn le_durate_brevi() {
    assert_eq!(durata_breve(Duration::from_secs(40)), "40 s");
    assert_eq!(durata_breve(Duration::from_secs(12 * 60)), "12 min");
    assert_eq!(
        durata_breve(Duration::from_secs(14 * 3600 + 5 * 60)),
        "14 h 5 min"
    );
}

/// `tolerance_rounds` (21-11-2026): within the tolerance a lost reply leaves
/// the last value, `Uncertain`; past it, `Bad`; an answer starts the count
/// again.
#[tokio::test(start_paused = true)]
async fn a_lost_reply_within_the_tolerance_keeps_the_last_value() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let regs = vec![mappa("a", 0, AreaModbus::Holding)];
    let mut dev = Finto::default();
    dev.registri.insert(0, 7);
    let mut tol = Tolerance::new(2);
    let giro = async |dev: &mut Finto, tol: &mut Tolerance| {
        let m = prepara(&db, &regs).await;
        leggi_giro(
            dev,
            &db,
            &m,
            OrdineModbus::Abcd,
            T,
            &mut Errori::default(),
            "prova",
            &[],
            0,
            tol,
            false,
        )
        .await
        .unwrap();
        val(&db, "a").await
    };
    assert_eq!(
        giro(&mut dev, &mut tol).await,
        (TagValue::Int(7), TagQuality::Good)
    );
    dev.mute.insert(0);
    assert_eq!(
        giro(&mut dev, &mut tol).await,
        (TagValue::Int(7), TagQuality::Uncertain)
    );
    assert_eq!(
        giro(&mut dev, &mut tol).await,
        (TagValue::Int(7), TagQuality::Uncertain)
    );
    assert_eq!(
        giro(&mut dev, &mut tol).await.1,
        TagQuality::Bad,
        "past the tolerance"
    );
    dev.mute.clear();
    assert_eq!(
        giro(&mut dev, &mut tol).await,
        (TagValue::Int(7), TagQuality::Good)
    );
    dev.mute.insert(0);
    assert_eq!(
        giro(&mut dev, &mut tol).await.1,
        TagQuality::Uncertain,
        "the count starts again"
    );
}

/// Zero tolerance is the behaviour before the field: one lost reply, `Bad`.
#[tokio::test(start_paused = true)]
async fn without_tolerance_a_lost_reply_is_bad_at_once() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let regs = vec![mappa("a", 0, AreaModbus::Holding)];
    let mut dev = Finto::default();
    dev.registri.insert(0, 7);
    let mut tol = Tolerance::default();
    let m = prepara(&db, &regs).await;
    leggi_giro(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        T,
        &mut Errori::default(),
        "prova",
        &[],
        0,
        &mut tol,
        false,
    )
    .await
    .unwrap();
    dev.mute.insert(0);
    leggi_giro(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        T,
        &mut Errori::default(),
        "prova",
        &[],
        0,
        &mut tol,
        false,
    )
    .await
    .unwrap();
    assert_eq!(val(&db, "a").await.1, TagQuality::Bad);
}

/// A session that falls (a Solarman stick closes TCP every ~30 min) is one
/// missed round within the tolerance (decision of the maintainer, 21-11-2026):
/// the tags stay uncertain, and go `Bad` only past it. Zero tolerance: `Bad`.
#[tokio::test(start_paused = true)]
async fn a_dropped_session_is_one_round_of_the_tolerance() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let regs = vec![mappa("a", 0, AreaModbus::Holding)];
    let mut dev = Finto::default();
    dev.registri.insert(0, 7);
    let mut u = vec![Unita {
        tolerance: Tolerance::new(2),
        ..Unita::da(&disp(1, regs.clone()), 1000)
    }];
    let m = prepara(&db, &regs).await;
    leggi_giro(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        T,
        &mut Errori::default(),
        "prova",
        &[],
        0,
        &mut u[0].tolerance,
        false,
    )
    .await
    .unwrap();
    assert_eq!(val(&db, "a").await, (TagValue::Int(7), TagQuality::Good));
    caduta_con_tolleranza(&db, &mut u, false).await;
    assert_eq!(
        val(&db, "a").await,
        (TagValue::Int(7), TagQuality::Uncertain),
        "one drop: uncertain"
    );
    caduta_con_tolleranza(&db, &mut u, false).await;
    caduta_con_tolleranza(&db, &mut u, false).await;
    assert_eq!(val(&db, "a").await.1, TagQuality::Bad, "past the tolerance");

    let mut senza = vec![Unita::da(&disp(1, regs.clone()), 1000)];
    let db2 = db_con(&[tag("a", "u16")], &[]).await;
    let m2 = prepara(&db2, &regs).await;
    leggi_giro(
        &mut dev,
        &db2,
        &m2,
        OrdineModbus::Abcd,
        T,
        &mut Errori::default(),
        "prova",
        &[],
        0,
        &mut senza[0].tolerance,
        false,
    )
    .await
    .unwrap();
    caduta_con_tolleranza(&db2, &mut senza, false).await;
    assert_eq!(
        val(&db2, "a").await.1,
        TagQuality::Bad,
        "zero tolerance: Bad at once, as before"
    );
}

/// The expected absence (17-12-2026, plan
/// `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`): while the
/// source is at rest a silent device keeps its last value, `Uncertain`, for
/// any number of rounds, even with zero tolerance; the state still says it
/// does not answer (the availability needs it). At the end of the rest the
/// count starts from zero: past the tolerance, `Bad`.
#[tokio::test(start_paused = true)]
async fn at_rest_a_silent_device_keeps_the_last_value_uncertain() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let stato = StatoSorgenti::new();
    stato.registra("inverter", ["1".into()]);
    let mut dev = Finto::default();
    dev.registri.insert(0, 7);
    let mut u = Unita {
        tolerance: Tolerance::new(2),
        ..Unita::da(&disp(1, vec![mappa("a", 0, AreaModbus::Holding)]), 1000)
    };
    giro_unita(&mut dev, &db, &mut u, &stato, "inverter")
        .await
        .unwrap();
    assert_eq!(val(&db, "a").await, (TagValue::Int(7), TagQuality::Good));

    stato.set_resting_sources(&["inverter".into()]);
    dev.mute.insert(1);
    for _ in 0..100 {
        giro_unita(&mut dev, &db, &mut u, &stato, "inverter")
            .await
            .unwrap();
        assert_eq!(
            val(&db, "a").await,
            (TagValue::Int(7), TagQuality::Uncertain),
            "at rest: never Bad"
        );
    }
    assert_eq!(
        stato.istantanea()["inverter"].dispositivi["1"].stato,
        Collegamento::NonRisponde,
        "the true state still says it"
    );
    // The session falls at rest (the bench with the contactor open): still
    // uncertain.
    let mut tutte = [u];
    for _ in 0..10 {
        caduta_con_tolleranza(&db, &mut tutte, true).await;
    }
    assert_eq!(val(&db, "a").await.1, TagQuality::Uncertain);
    let [mut u] = tutte;

    // The rest ends and the device is still silent: the normal tolerance.
    stato.set_resting_sources(&[]);
    for _ in 0..2 {
        giro_unita(&mut dev, &db, &mut u, &stato, "inverter")
            .await
            .unwrap();
        assert_eq!(val(&db, "a").await.1, TagQuality::Uncertain);
    }
    giro_unita(&mut dev, &db, &mut u, &stato, "inverter")
        .await
        .unwrap();
    assert_eq!(
        val(&db, "a").await.1,
        TagQuality::Bad,
        "after the rest, past the tolerance: the inverter that does not wake up"
    );
}

/// A device that answers at rest is normal: its value is `Good`. Zero
/// tolerance at rest is still uncertain, and a fall after the rest with zero
/// tolerance is `Bad` at once, as before.
#[tokio::test(start_paused = true)]
async fn at_rest_a_device_that_answers_is_good() {
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let stato = StatoSorgenti::new();
    stato.registra("inverter", ["1".into()]);
    stato.set_resting_sources(&["inverter".into()]);
    let mut dev = Finto::default();
    dev.registri.insert(0, 9);
    let mut u = vec![Unita::da(
        &disp(1, vec![mappa("a", 0, AreaModbus::Holding)]),
        1000,
    )];
    giro_unita(&mut dev, &db, &mut u[0], &stato, "inverter")
        .await
        .unwrap();
    assert_eq!(val(&db, "a").await, (TagValue::Int(9), TagQuality::Good));
    assert_eq!(
        stato.istantanea()["inverter"].dispositivi["1"].stato,
        Collegamento::Ok
    );
    caduta_con_tolleranza(&db, &mut u, true).await;
    assert_eq!(
        val(&db, "a").await,
        (TagValue::Int(9), TagQuality::Uncertain),
        "zero tolerance, at rest: uncertain"
    );
    caduta_con_tolleranza(&db, &mut u, false).await;
    assert_eq!(val(&db, "a").await.1, TagQuality::Bad, "no rest: as before");
}

// ── The silence at rest (17-12-2026, phase P3a) ─────────────────────────────

/// The log lines of a test, with their level: installed as the default
/// subscriber of the test thread (the tests run on one thread).
#[derive(Clone, Default)]
struct Righe(Arc<std::sync::Mutex<Vec<(tracing::Level, String)>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Righe {
    fn on_event(&self, ev: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct Testo(String);
        impl tracing::field::Visit for Testo {
            fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
                if f.name() == "message" {
                    self.0 = format!("{v:?}");
                }
            }
        }
        let mut t = Testo(String::new());
        ev.record(&mut t);
        self.0.lock().unwrap().push((*ev.metadata().level(), t.0));
    }
}

impl Righe {
    fn installa(&self) -> tracing::subscriber::DefaultGuard {
        use tracing_subscriber::layer::SubscriberExt;
        tracing::subscriber::set_default(tracing_subscriber::registry().with(self.clone()))
    }

    /// The lines at `level` (WARN and INFO are what the panel log shows).
    fn a(&self, level: tracing::Level) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(l, _)| *l == level)
            .map(|(_, t)| t.clone())
            .collect()
    }

    /// The WARN and INFO lines.
    fn visibili(&self) -> Vec<String> {
        let mut v = self.a(tracing::Level::WARN);
        v.extend(self.a(tracing::Level::INFO));
        v
    }

    fn svuota(&self) {
        self.0.lock().unwrap().clear();
    }
}

/// A device with a block (registers 0..1, tag «b») and a free mapping
/// (register 10, tag «a»), with a tolerance of 2 rounds.
fn unita_con_blocco() -> Unita {
    Unita {
        tolerance: Tolerance::new(2),
        ..Unita::da(
            &DispositivoModbus {
                blocchi: vec![blocco(0, 1, 1)],
                ..disp(
                    1,
                    vec![
                        mappa("b", 0, AreaModbus::Holding),
                        mappa("a", 10, AreaModbus::Holding),
                    ],
                )
            },
            1000,
        )
    }
}

async fn giri(n: usize, dev: &mut Finto, db: &TagDb, u: &mut Unita, stato: &StatoSorgenti) {
    for _ in 0..n {
        giro_unita(dev, db, u, stato, "inverter").await.unwrap();
    }
}

/// At rest a silent device writes no WARN and no INFO, from `giro_unita` and
/// from `leggi_giro` (the block and the mapping), however many rounds; its
/// tags keep the last value, uncertain; the state says once that it does not
/// answer. When it answers at rest its values are `Good`, without the line
/// «risponde di nuovo».
#[tokio::test(start_paused = true)]
async fn at_rest_a_silent_device_writes_no_warn() {
    let righe = Righe::default();
    let _g = righe.installa();
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let stato = StatoSorgenti::new();
    stato.registra("inverter", ["1".into()]);
    let mut dev = Finto::default();
    dev.registri.insert(0, 5);
    dev.registri.insert(10, 7);
    let mut u = unita_con_blocco();
    giri(1, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(val(&db, "a").await, (TagValue::Int(7), TagQuality::Good));

    stato.set_resting_sources(&["inverter".into()]);
    dev.mute.insert(1);
    giri(100, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(righe.visibili(), Vec::<String>::new(), "no line at rest");
    assert!(
        righe
            .a(tracing::Level::DEBUG)
            .iter()
            .any(|l| l.contains("expected absence")),
        "the silence is still in DEBUG"
    );
    assert_eq!(
        val(&db, "a").await,
        (TagValue::Int(7), TagQuality::Uncertain)
    );
    assert_eq!(
        val(&db, "b").await,
        (TagValue::Int(5), TagQuality::Uncertain)
    );
    assert_eq!(
        stato.istantanea()["inverter"].dispositivi["1"].stato,
        Collegamento::NonRisponde,
        "the state says it: the availability needs it"
    );
    assert!(!u.assente(), "not said in the log");

    dev.mute.clear();
    dev.registri.insert(10, 8);
    giri(1, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(val(&db, "a").await, (TagValue::Int(8), TagQuality::Good));
    assert_eq!(val(&db, "b").await, (TagValue::Int(5), TagQuality::Good));
    assert_eq!(
        stato.istantanea()["inverter"].dispositivi["1"].stato,
        Collegamento::Ok
    );
    assert_eq!(righe.visibili(), Vec::<String>::new());
}

/// A tag never read (the panel switched on at night, the source already at
/// rest) stays without a value: the rest does not invent one, and does not
/// make it `Bad`, through the rounds and through the falls of the session.
#[tokio::test(start_paused = true)]
async fn at_rest_a_tag_never_read_stays_without_a_value() {
    let righe = Righe::default();
    let _g = righe.installa();
    let defs = [tag("a", "u16"), tag("b", "u16")];
    let db = db_con(&defs, &[]).await;
    // Seeded as the runtime does when the project opens: the initial value,
    // uncertain, never received (timestamp 0).
    for t in &defs {
        db.semina(t.id.clone(), t.initial_value()).await;
    }
    let iniziale = |id: &str| {
        let t = defs.iter().find(|t| t.id == id).unwrap();
        (t.initial_value(), TagQuality::Uncertain)
    };
    let stato = StatoSorgenti::new();
    stato.registra("inverter", ["1".into()]);
    stato.set_resting_sources(&["inverter".into()]);
    let mut dev = Finto::default();
    dev.mute.insert(1);
    let mut u = [unita_con_blocco()];
    for _ in 0..10 {
        giri(10, &mut dev, &db, &mut u[0], &stato).await;
        caduta_con_tolleranza(&db, &mut u, true).await;
    }
    for id in ["a", "b"] {
        assert_eq!(val(&db, id).await, iniziale(id), "{id}: at rest, not Bad");
        assert_eq!(
            db.get(id).await.unwrap().timestamp_ms,
            0,
            "{id}: never received"
        );
    }
    assert_eq!(righe.visibili(), Vec::<String>::new(), "no line at rest");

    // Without the rest the same rounds make it `Bad`: the test sees the rest.
    stato.set_resting_sources(&[]);
    giri(3, &mut dev, &db, &mut u[0], &stato).await;
    assert_eq!(val(&db, "a").await.1, TagQuality::Bad);
}

/// A device said absent before the rest (a WARN at 16:40, the rest from
/// 17:00) that answers at rest: no line «risponde di nuovo» at rest.
#[tokio::test(start_paused = true)]
async fn a_device_said_before_the_rest_comes_back_without_a_line() {
    let righe = Righe::default();
    let _g = righe.installa();
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let stato = StatoSorgenti::new();
    stato.registra("inverter", ["1".into()]);
    let mut dev = Finto::default();
    dev.mute.insert(1);
    let mut u = unita_con_blocco();
    giri(3, &mut dev, &db, &mut u, &stato).await;
    let warn = righe.a(tracing::Level::WARN);
    assert_eq!(warn.len(), 3, "device, block and mapping: {warn:?}");
    assert!(u.assente());

    stato.set_resting_sources(&["inverter".into()]);
    righe.svuota();
    giri(5, &mut dev, &db, &mut u, &stato).await;
    dev.mute.clear();
    giri(1, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(righe.visibili(), Vec::<String>::new());
    assert_eq!(val(&db, "a").await.1, TagQuality::Good);
    assert!(!u.assente());
}

/// The rest ends and the device is still silent: the counters start from
/// zero, and the real fault is said once, after [`GIRI_PER_DIRLO`] rounds
/// (the inverter that does not wake up). Then the tolerance sends the tags
/// to `Bad`.
#[tokio::test(start_paused = true)]
async fn after_the_rest_the_first_failure_is_said_once() {
    let righe = Righe::default();
    let _g = righe.installa();
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let stato = StatoSorgenti::new();
    stato.registra("inverter", ["1".into()]);
    let mut dev = Finto::default();
    dev.registri.insert(10, 7);
    let mut u = unita_con_blocco();
    giri(1, &mut dev, &db, &mut u, &stato).await;
    stato.set_resting_sources(&["inverter".into()]);
    dev.mute.insert(1);
    giri(20, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(righe.visibili(), Vec::<String>::new());

    stato.set_resting_sources(&[]);
    giri(GIRI_PER_DIRLO as usize - 1, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(
        righe.visibili(),
        Vec::<String>::new(),
        "not before {GIRI_PER_DIRLO} rounds"
    );
    assert_eq!(val(&db, "a").await.1, TagQuality::Uncertain);
    giri(1, &mut dev, &db, &mut u, &stato).await;
    let dispositivo = |righe: &Righe| {
        righe
            .a(tracing::Level::WARN)
            .iter()
            .filter(|l| l.contains("il dispositivo non risponde"))
            .count()
    };
    assert_eq!(dispositivo(&righe), 1, "{:?}", righe.visibili());
    assert_eq!(
        righe.a(tracing::Level::WARN).len(),
        3,
        "device, block and mapping, once each: {:?}",
        righe.visibili()
    );
    assert_eq!(val(&db, "a").await.1, TagQuality::Bad, "past the tolerance");
    assert!(u.assente());
    giri(20, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(righe.a(tracing::Level::WARN).len(), 3, "and not again");
}

/// At rest a silent device is polled as always: at its interval, then every
/// minute after [`ASSENZA_LUNGA`]. An answer brings back its interval; so
/// does the end of the rest, to find the device that wakes up.
#[tokio::test(start_paused = true)]
async fn at_rest_a_silent_device_slows_down_as_always() {
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let stato = StatoSorgenti::new();
    stato.registra("inverter", ["1".into()]);
    stato.set_resting_sources(&["inverter".into()]);
    let mut dev = Finto::default();
    dev.mute.insert(1);
    let mut u = unita_con_blocco();
    giri(GIRI_PER_DIRLO as usize, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(u.intervallo_adesso(), Duration::from_millis(1000));
    tokio::time::advance(ASSENZA_LUNGA).await;
    assert_eq!(
        u.intervallo_adesso(),
        INTERVALLO_ASSENTE,
        "slower at rest too"
    );
    dev.mute.clear();
    giri(1, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(u.intervallo_adesso(), Duration::from_millis(1000));

    dev.mute.insert(1);
    giri(GIRI_PER_DIRLO as usize, &mut dev, &db, &mut u, &stato).await;
    tokio::time::advance(ASSENZA_LUNGA).await;
    assert_eq!(u.intervallo_adesso(), INTERVALLO_ASSENTE);
    stato.set_resting_sources(&[]);
    giri(1, &mut dev, &db, &mut u, &stato).await;
    assert_eq!(
        u.intervallo_adesso(),
        Duration::from_millis(1000),
        "the rest ended: its own interval, to find the device that wakes up"
    );
}

/// The connection lines go to DEBUG at rest, even when no device was said
/// absent (a transport that falls never runs a round).
#[test]
fn at_rest_the_connection_lines_are_quiet() {
    let stato = StatoSorgenti::new();
    let mut u = vec![unita_con_blocco()];
    assert!(!quieto(&stato, "inverter", &u));
    stato.set_resting_sources(&["inverter".into()]);
    assert!(quieto(&stato, "inverter", &u));
    assert!(!quieto(&stato, "altro", &u));
    stato.set_resting_sources(&[]);
    u[0].detto_muto = true;
    assert!(quieto(&stato, "inverter", &u), "absent and said, as before");
}

/// A TCP port that refuses (127.0.0.1 with no server, the bench with the
/// contactor open): at rest no WARN and no INFO, from the plugin and from the
/// reconnection; at the first fall after the rest the line «sessione caduta»,
/// even within the hour of the same line said before the rest. Real time:
/// about 6 s.
#[tokio::test]
async fn at_rest_a_refused_connection_writes_no_line() {
    let righe = Righe::default();
    let _g = righe.installa();
    let port = {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        l.local_addr().unwrap().port()
    };
    let cfg: ModbusTcpConfig = serde_json::from_value(serde_json::json!({
        "id": "absent", "host": "127.0.0.1", "port": port,
        "reconnect_max_s": 1, "poll_interval_ms": 100,
        "registers": [{ "tag": "absent.value", "address": 0 }],
    }))
    .unwrap();
    let stato = Arc::new(StatoSorgenti::new());
    let cancel = CancellationToken::new();
    let task = tokio::spawn(run(
        cfg,
        Arc::new(TagDb::new(64)),
        Arc::new(TagWriteBus::new()),
        stato.clone(),
        cancel.clone(),
    ));
    let cadute = |righe: &Righe| {
        righe
            .a(tracing::Level::WARN)
            .iter()
            .filter(|l| l.contains("sessione caduta"))
            .count()
    };
    let aspetta_caduta = async |righe: &Righe, n: usize| {
        for _ in 0..40 {
            if cadute(righe) >= n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no «sessione caduta»: {:?}", righe.visibili());
    };
    aspetta_caduta(&righe, 1).await;

    stato.set_resting_sources(&["absent".into()]);
    tokio::time::sleep(Duration::from_millis(200)).await;
    righe.svuota();
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert_eq!(righe.visibili(), Vec::<String>::new(), "no line at rest");
    assert!(
        righe
            .a(tracing::Level::DEBUG)
            .iter()
            .any(|l| l.contains("expected absence")),
        "the falls at rest are in DEBUG: {:?}",
        righe.a(tracing::Level::DEBUG)
    );

    stato.set_resting_sources(&[]);
    aspetta_caduta(&righe, 1).await;
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(cadute(&righe), 1, "said once: {:?}", righe.visibili());
    assert!(
        righe
            .a(tracing::Level::INFO)
            .iter()
            .any(|l| l.contains("Modbus TCP: connessione")),
        "the connection lines are back"
    );
    cancel.cancel();
    task.await.unwrap();
}

/// The recovery line says how long an error answer lasted, not «0 s»
/// (collaudo of 2.26.0-rc.23).
#[tokio::test(start_paused = true)]
async fn the_recovery_of_an_error_says_how_long_it_lasted() {
    let mut e = Errori::default();
    assert!(e.errore("blocco@0"));
    tokio::time::advance(Duration::from_secs(11)).await;
    let d = e.risposta("blocco@0").unwrap();
    assert!(d >= Duration::from_secs(11), "{d:?}");
}

#[test]
fn the_line_says_what_happens_to_the_tags() {
    assert_eq!(destino_dei_tag(0), "Bad");
    assert_eq!(destino_dei_tag(3), "incerti per 3 giri, poi Bad");
}

/// The test read of the IDE goes into the running session, between two rounds,
/// on the connection the bus already has (05-12-2026, plan
/// docs/plans/2026-12-05-valori-live-dei-dispositivi.md, phase 1). No tag is
/// written: «c» has no tag.
#[tokio::test(start_paused = true)]
async fn a_test_read_goes_through_the_running_session() {
    use crate::test_read::{Job, RowResult, TestRead, TestRow};
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let mut dev = Finto::default();
    dev.per_unita.insert((7, 3), 2350);
    dev.per_unita.insert((7, 4), 0b1000);
    dev.eccezioni.insert(40);
    let mut unita = vec![Unita::da(
        &disp(1, vec![mappa("a", 0, AreaModbus::Holding)]),
        60_000,
    )];
    let stato = StatoSorgenti::new();
    let (_wtx, wrx) = mpsc::channel(4);
    let wrx = Mutex::new(wrx);
    let (ttx, trx) = mpsc::channel::<Job>(4);
    let trx = Mutex::new(trx);
    let cancel = CancellationToken::new();
    let c = cancel.clone();
    let row = |address: u16, formato: Option<&str>, bit: Option<u8>, scale: f64| TestRow {
        area: AreaModbus::Holding,
        address,
        formato: formato.map(str::to_string),
        bit,
        scale,
        testi: None,
    };
    let ask = async move {
        let (reply, answer) = tokio::sync::oneshot::channel();
        let req = TestRead {
            unit_id: 7,
            ordine: OrdineModbus::Abcd,
            timeout_ms: 100,
            rows: vec![
                row(3, Some("u16"), None, 0.01),
                row(4, None, Some(3), 1.0),
                row(40, Some("u16"), None, 1.0),
            ],
        };
        ttx.send(Job::Read { req, reply }).await.unwrap();
        let out = answer.await.unwrap().unwrap();
        c.cancel();
        out
    };
    let (r, out) = tokio::join!(
        sessione(
            dev,
            "bus",
            &mut unita,
            &db,
            &stato,
            &wrx,
            Some(&trx),
            &cancel
        ),
        ask
    );
    r.unwrap();
    assert_eq!(
        out[0],
        RowResult {
            value: Some(TagValue::Float(23.5)),
            error: None
        }
    );
    assert_eq!(out[1].value, Some(TagValue::Bool(true)));
    assert!(
        out[2]
            .error
            .as_deref()
            .unwrap()
            .contains("Illegal data address"),
        "{:?}",
        out[2]
    );
    assert!(db.get("c").await.is_none(), "a test read writes no tag");
}

// ── host_tag and reconnect_max_s (09-12-2026, power-cycle bench) ─────────────

/// A Modbus TCP slave on `ip:port` that answers each «read holding registers»
/// with `value` in every register.
async fn slave_on(ip: &str, port: u16, value: u16) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind((ip, port)).await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut c, _)) = l.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut h = [0u8; 12];
                while c.read_exact(&mut h).await.is_ok() {
                    let (unit, fc) = (h[6], h[7]);
                    let qty = u16::from_be_bytes([h[10], h[11]]);
                    let mut out = vec![h[0], h[1], 0, 0];
                    out.extend_from_slice(&(3 + 2 * qty).to_be_bytes());
                    out.extend_from_slice(&[unit, fc, (2 * qty) as u8]);
                    for _ in 0..qty {
                        out.extend_from_slice(&value.to_be_bytes());
                    }
                    if c.write_all(&out).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    port
}

async fn wait_for(db: &TagDb, id: &str, want: f64) -> bool {
    for _ in 0..80 {
        if let Some(s) = db.get(id).await {
            if s.quality == TagQuality::Good && matches!(s.value, TagValue::Float(v) if v == want) {
                return true;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

#[tokio::test]
async fn host_tag_moves_the_session_to_another_device() {
    let port = slave_on("127.0.0.1", 0, 111).await;
    // The same port on another loopback address: only the host changes.
    slave_on("127.0.0.2", port, 222).await;
    let cfg: ModbusTcpConfig = serde_json::from_value(serde_json::json!({
        "id": "dut", "host": "", "port": port, "host_tag": "dut.ip",
        "reconnect_max_s": 1, "poll_interval_ms": 100,
        "registers": [{ "tag": "dut.counter", "address": 0 }],
    }))
    .unwrap();
    let db = Arc::new(TagDb::new(256));
    db.ingest(
        "dut.ip".into(),
        TagValue::Str("127.0.0.1".into()),
        TagQuality::Good,
    )
    .await;
    let cancel = CancellationToken::new();
    let task = tokio::spawn(run(
        cfg,
        db.clone(),
        Arc::new(TagWriteBus::new()),
        Arc::new(StatoSorgenti::new()),
        cancel.clone(),
    ));
    assert!(
        wait_for(&db, "dut.counter", 111.0).await,
        "the first device is read"
    );
    db.ingest(
        "dut.ip".into(),
        TagValue::Str("127.0.0.2".into()),
        TagQuality::Good,
    )
    .await;
    assert!(
        wait_for(&db, "dut.counter", 222.0).await,
        "the new address is read"
    );
    cancel.cancel();
    task.await.unwrap();
}

#[tokio::test]
async fn an_empty_address_waits_for_host_tag() {
    let port = slave_on("127.0.0.1", 0, 7).await;
    let cfg: ModbusTcpConfig = serde_json::from_value(serde_json::json!({
        "id": "dut", "host": "", "port": port, "host_tag": "dut.ip",
        "reconnect_max_s": 1, "poll_interval_ms": 100,
        "registers": [{ "tag": "dut.counter", "address": 0 }],
    }))
    .unwrap();
    let db = Arc::new(TagDb::new(256));
    let cancel = CancellationToken::new();
    let task = tokio::spawn(run(
        cfg,
        db.clone(),
        Arc::new(TagWriteBus::new()),
        Arc::new(StatoSorgenti::new()),
        cancel.clone(),
    ));
    tokio::time::sleep(Duration::from_millis(300)).await;
    db.ingest(
        "dut.ip".into(),
        TagValue::Str("127.0.0.1".into()),
        TagQuality::Good,
    )
    .await;
    // With the ceiling of 1 s the source tries again soon, and reads.
    assert!(wait_for(&db, "dut.counter", 7.0).await);
    cancel.cancel();
    task.await.unwrap();
}

/// Una scrittura a un dispositivo muto non blocca il bus (17-12-2026): prima
/// la richiesta restava appesa per sempre, il giro non ripartiva e i tag degli
/// altri dispositivi restavano `Good` col valore vecchio.
#[tokio::test(start_paused = true)]
async fn una_scrittura_a_un_dispositivo_muto_scade_e_si_conta() {
    let db = db_con(&[istanza("m1", "motore")], &[tipo_motore()]).await;
    let mut dev = Finto::default();
    dev.mute.insert(1);
    dev.imposta_unita(1);
    let regs = [mappa("m1", 100, AreaModbus::Holding)];
    let m = prepara(&db, &regs).await;
    let senza_risposta = scrivi(
        &mut dev,
        &db,
        &m,
        OrdineModbus::Abcd,
        Duration::from_millis(500),
        ("m1".into(), Some(".velocita".into()), TagValue::Float(50.0)),
        "p",
    )
    .await
    .unwrap();
    assert_eq!(senza_risposta, 1);
    assert!(dev.scritture.is_empty());
}

// ── The port lent to the commissioning (17-12-2026, phase 5) ────────────────

/// A serial bus of one device at unit 3 that reads tag «a» = 42, run with
/// [`sessioni_rtu`] on fake ports. `opens` counts the openings of the port.
struct BusDiProva {
    cfg: ModbusRtuConfig,
    db: TagDb,
    stato: StatoSorgenti,
    registration: crate::test_read::Registration,
    opens: Arc<std::sync::atomic::AtomicU32>,
    cancel: CancellationToken,
    wtx: mpsc::Sender<WriteRequest>,
    wrx: Mutex<mpsc::Receiver<WriteRequest>>,
}

impl BusDiProva {
    async fn new(id: &str) -> Self {
        let cfg: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
            "id": id, "device": format!("/dev/sws-test-{id}"), "baud_rate": 9600,
            "devices": [{"unit_id": 3, "nome": "contatore"}],
        }))
        .unwrap();
        let stato = StatoSorgenti::new();
        stato.registra(&cfg.id, ["3".to_string()]);
        let (wtx, wrx) = mpsc::channel(4);
        Self {
            wtx,
            wrx: Mutex::new(wrx),
            registration: crate::test_read::register_rtu(&cfg),
            db: db_con(&[tag("a", "u16")], &[]).await,
            stato,
            cfg,
            opens: Default::default(),
            cancel: CancellationToken::new(),
        }
    }

    fn endpoint(&self) -> String {
        crate::test_read::endpoint_rtu(&self.cfg)
    }

    /// The bus, until `cancel`, with lends of at most `lend_max`.
    async fn run(&self, lend_max: Duration) -> anyhow::Result<()> {
        let mut unita = vec![Unita::da(
            &disp(3, vec![mappa("a", 0, AreaModbus::Holding)]),
            1_000,
        )];
        let opens = self.opens.clone();
        let open = move |_quiet: bool| {
            opens.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async {
                let mut dev = Finto::default();
                dev.per_unita.insert((3, 0), 42);
                Ok(dev)
            }
        };
        sessioni_rtu(
            open,
            &self.cfg.id,
            &self.endpoint(),
            &mut unita,
            &self.db,
            &self.stato,
            &self.wrx,
            &self.registration.rx,
            &self.cancel,
            lend_max,
        )
        .await
    }

    fn opens(&self) -> u32 {
        self.opens.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn tx(&self) -> mpsc::Sender<crate::test_read::Job> {
        crate::test_read::running_line(&self.cfg.id, &self.endpoint())
            .unwrap()
            .0
    }

    fn bus_state(&self) -> Collegamento {
        self.stato.istantanea()[&self.cfg.id].bus.stato
    }

    fn read(&self) -> crate::test_read::TestRead {
        crate::test_read::TestRead {
            unit_id: 3,
            ordine: OrdineModbus::Abcd,
            timeout_ms: 100,
            rows: vec![crate::test_read::TestRow {
                area: AreaModbus::Holding,
                address: 0,
                formato: None,
                bit: None,
                scale: 1.0,
                testi: None,
            }],
        }
    }
}

/// The bus closes its port for the lend, says so (registry, status, tags
/// `Uncertain`), refuses the jobs of the IDE without opening anything, and
/// opens the port again when it comes back: no fall, no backoff.
#[tokio::test(start_paused = true)]
async fn the_bus_lends_its_port_and_opens_it_again() {
    use crate::prestito::{borrow, is_lent, BusLent};
    use crate::test_read::{read_rtu, Job};
    let b = BusDiProva::new("lend_resume").await;
    let drive = async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(val(&b.db, "a").await, (TagValue::Int(42), TagQuality::Good));
        assert_eq!(b.bus_state(), Collegamento::Ok);
        let tx = b.tx();
        let lent = borrow(&tx, Duration::from_secs(10)).await.unwrap();
        assert!(is_lent(&b.cfg.id));
        assert_eq!(b.opens(), 1);
        assert_eq!(b.bus_state(), Collegamento::InMessaInServizio);
        assert_eq!(
            b.stato.istantanea()[&b.cfg.id].dispositivi["3"].stato,
            Collegamento::InMessaInServizio
        );
        assert_eq!(
            val(&b.db, "a").await,
            (TagValue::Int(42), TagQuality::Uncertain)
        );
        // A test read: «bus in commissioning», and no port opened.
        let e = read_rtu(&b.cfg, b.read()).await.unwrap_err();
        assert!(e.downcast_ref::<BusLent>().is_some(), "{e}");
        assert!(e.to_string().contains("messa in servizio"), "{e}");
        // A job already on its way to the bus: refused at once, not after
        // the lend.
        let (reply, answer) = tokio::sync::oneshot::channel();
        tx.send(Job::Read {
            req: b.read(),
            reply,
        })
        .await
        .unwrap();
        let e = answer.await.unwrap().unwrap_err();
        assert!(e.downcast_ref::<BusLent>().is_some(), "{e}");
        // A tag write during the lend is dropped, not kept for later.
        b.wtx
            .send(("a".into(), None, TagValue::Int(7)))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert_eq!(b.wtx.capacity(), 4, "the write did not wait for the port");
        assert_eq!(b.opens(), 1, "the port stays closed during the lend");
        lent.resume();
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(b.opens(), 2, "the port opens again");
        assert!(!is_lent(&b.cfg.id));
        assert_eq!(b.bus_state(), Collegamento::Ok);
        assert_eq!(val(&b.db, "a").await, (TagValue::Int(42), TagQuality::Good));
        let rows = read_rtu(&b.cfg, b.read()).await.unwrap();
        assert_eq!(rows[0].value, Some(TagValue::Int(42)));
        b.cancel.cancel();
    };
    let (r, ()) = tokio::join!(b.run(Duration::from_secs(300)), drive);
    r.unwrap();
}

/// A lend nobody gives back (an IDE that went away): the bus takes the port
/// back by itself after the maximum time.
#[tokio::test(start_paused = true)]
async fn a_lend_not_given_back_ends_by_itself() {
    use crate::prestito::{borrow, is_lent};
    let b = BusDiProva::new("lend_max").await;
    let drive = async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let lent = borrow(&b.tx(), Duration::from_secs(10)).await.unwrap();
        tokio::time::sleep(Duration::from_secs(299)).await;
        assert!(is_lent(&b.cfg.id));
        assert_eq!(b.opens(), 1);
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert!(!is_lent(&b.cfg.id), "the bus took the port back");
        assert_eq!(b.opens(), 2);
        assert_eq!(b.bus_state(), Collegamento::Ok);
        // Given back late: nothing happens.
        drop(lent);
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(b.opens(), 2);
        b.cancel.cancel();
    };
    let (r, ()) = tokio::join!(b.run(Duration::from_secs(300)), drive);
    r.unwrap();
}

/// A bus stopped during a lend ends at once, and leaves the registry.
#[tokio::test(start_paused = true)]
async fn a_bus_stopped_during_a_lend_ends() {
    use crate::prestito::{borrow, is_lent};
    let b = BusDiProva::new("lend_cancel").await;
    let drive = async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let _lent = borrow(&b.tx(), Duration::from_secs(10)).await.unwrap();
        b.cancel.cancel();
    };
    let (r, ()) = tokio::join!(b.run(Duration::from_secs(300)), drive);
    r.unwrap();
    assert!(!is_lent(&b.cfg.id));
    assert_eq!(b.opens(), 1);
}

/// A borrower that gave up before the session took its request: the bus
/// does not close its port.
#[tokio::test(start_paused = true)]
async fn a_lend_given_up_before_its_turn_is_not_done() {
    use crate::prestito::{is_lent, new_lend};
    use crate::test_read::Job;
    let b = BusDiProva::new("lend_given_up").await;
    let drive = async {
        let (lend, released, lent) = new_lend();
        drop(released);
        drop(lent);
        b.tx().send(Job::Lend(lend)).await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(b.opens(), 1);
        assert!(!is_lent(&b.cfg.id));
        assert_eq!(b.bus_state(), Collegamento::Ok);
        b.cancel.cancel();
    };
    let (r, ()) = tokio::join!(b.run(Duration::from_secs(300)), drive);
    r.unwrap();
}

/// A bus that does not lend its port (Modbus TCP, `sessione`): the borrower
/// hears it at once, and the session goes on.
#[tokio::test(start_paused = true)]
async fn a_tcp_session_does_not_lend_its_port() {
    use crate::prestito::borrow;
    use crate::test_read::Job;
    let db = db_con(&[tag("a", "u16")], &[]).await;
    let mut dev = Finto::default();
    dev.per_unita.insert((3, 0), 42);
    let mut unita = vec![Unita::da(
        &disp(3, vec![mappa("a", 0, AreaModbus::Holding)]),
        1_000,
    )];
    let stato = StatoSorgenti::new();
    let (_wtx, wrx) = mpsc::channel(4);
    let wrx = Mutex::new(wrx);
    let (ttx, trx) = mpsc::channel::<Job>(4);
    let trx = Mutex::new(trx);
    let cancel = CancellationToken::new();
    let drive = async {
        let e = borrow(&ttx, Duration::from_secs(10)).await.unwrap_err();
        assert!(e.to_string().contains("non ha prestato"), "{e}");
        tokio::time::sleep(Duration::from_secs(2)).await;
        cancel.cancel();
    };
    let (r, ()) = tokio::join!(
        sessione(
            dev,
            "bus_tcp",
            &mut unita,
            &db,
            &stato,
            &wrx,
            Some(&trx),
            &cancel
        ),
        drive
    );
    r.unwrap();
    assert_eq!(val(&db, "a").await, (TagValue::Int(42), TagQuality::Good));
}

/// The commissioning at another serial than the running bus: the bus lends
/// its port, the recipe goes to a port of its own (here it does not exist),
/// and the bus opens its port again, also after a failure.
#[tokio::test]
async fn the_commissioning_at_another_serial_borrows_the_port() {
    use crate::messa_in_servizio::{commission_rtu, Commission, Errore};
    use crate::prestito::is_lent;
    let b = BusDiProva::new("lend_commission").await;
    let drive = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut r = ricetta(1, 5);
        r.attuale.seriale.baud_rate = 38400;
        let e = commission_rtu(
            &b.cfg,
            Commission {
                ricetta: r,
                dispositivo: Some("analizzatore".into()),
                timeout_ms: 100,
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&e, Errore::Guasto(g) if g.to_string().contains("/dev/sws-test-lend_commission")),
            "{e:?}"
        );
        for _ in 0..50 {
            if b.opens() == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(b.opens(), 2, "the bus opens its port again");
        assert!(!is_lent(&b.cfg.id));
        b.cancel.cancel();
    };
    let (r, ()) = tokio::join!(b.run(Duration::from_secs(300)), drive);
    r.unwrap();
}

/// The supervisor waits for a lent bus at most its bound.
#[tokio::test(start_paused = true)]
async fn waiting_for_a_lent_bus_is_bounded() {
    use crate::prestito::{mark_lent, wait_returned};
    let ids = vec!["lend_wait".to_string()];
    let mark = mark_lent("lend_wait", "rtu:/dev/sws-test-lend-wait");
    assert!(!wait_returned(&ids, Duration::from_secs(90)).await);
    let back = async {
        tokio::time::sleep(Duration::from_secs(5)).await;
        drop(mark);
    };
    let (ok, ()) = tokio::join!(wait_returned(&ids, Duration::from_secs(90)), back);
    assert!(ok);
    assert!(wait_returned(&["nobody".to_string()], Duration::ZERO).await);
}

/// The tags of a lent bus go `Uncertain`, but a tag already `Bad` stays
/// `Bad`: here a value out of its plausibility limits, which is `Bad` without
/// any tolerance round. A lend does not make it look better.
#[tokio::test]
async fn a_lend_leaves_a_bad_tag_bad() {
    let db = db_con(&[tag("a", "u16"), tag("b", "u16")], &[]).await;
    let mut b = mappa("b", 1, AreaModbus::Holding);
    b.max = Some(10.0);
    let regs = vec![mappa("a", 0, AreaModbus::Holding), b];
    let mut dev = Finto::default();
    dev.registri.insert(0, 42);
    dev.registri.insert(1, 99);
    // A value read before: the implausible one marks it `Bad`.
    db.ingest("b".into(), TagValue::Int(5), TagQuality::Good)
        .await;
    giro(&mut dev, &db, &regs, OrdineModbus::Abcd)
        .await
        .unwrap();
    assert_eq!(val(&db, "a").await, (TagValue::Int(42), TagQuality::Good));
    assert_eq!(val(&db, "b").await.1, TagQuality::Bad);
    let unita = vec![Unita::da(&disp(3, regs), 1_000)];
    crate::prestito::tags_uncertain(&db, &unita).await;
    assert_eq!(
        val(&db, "a").await,
        (TagValue::Int(42), TagQuality::Uncertain)
    );
    assert_eq!(val(&db, "b").await.1, TagQuality::Bad);
}
