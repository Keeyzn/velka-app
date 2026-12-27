//! Non-régression de l'analyse des messages IRC : l'empreinte du résultat est celle relevée sur la version 3.1.0.
use crate::chat::parse;

/// Messages bruts tels que Twitch les envoie : texte, emotes (prête « 25 », absente « 354 »), action, mention,
/// réponse, lien, emoji, texte long replié, couleur absente ou invalide, badges, pseudo sans nom affiché.
const LIGNES: &[&str] = &[
    "@badge-info=subscriber/12;badges=subscriber/12,premium/1;color=#1E90FF;display-name=Alice;emotes=;id=a1;mod=0;room-id=1;subscriber=1;tmi-sent-ts=1;turbo=0;user-id=10;user-type= :alice!alice@alice.tmi.twitch.tv PRIVMSG #chaine :salut tout le monde, ça va ?",
    "@badges=;color=#FF4500;display-name=Bob;emotes=25:0-4,17-21;id=b2 :bob!bob@bob.tmi.twitch.tv PRIVMSG #chaine :Kappa trop drôle Kappa",
    "@color=;display-name=carol;id=c3 :carol!carol@carol.tmi.twitch.tv PRIVMSG #chaine :\u{1}ACTION danse sur la musique\u{1}",
    "@color=#00FF7F;display-name=Dave;id=d4 :dave!dave@dave.tmi.twitch.tv PRIVMSG #chaine :@Moi tu as vu le dernier match ?",
    "@color=#8A2BE2;display-name=Eve;id=e5 :eve!eve@eve.tmi.twitch.tv PRIVMSG #chaine :regardez https://www.twitch.tv/videos/123456 c'est fou",
    "@color=#DAA520;display-name=Frank;id=f6;reply-parent-msg-id=a1;reply-parent-display-name=Alice :frank!frank@frank.tmi.twitch.tv PRIVMSG #chaine :@Alice d'accord avec toi",
    "@color=#2E8B57;display-name=Gaëlle;id=g7 :gaelle!gaelle@gaelle.tmi.twitch.tv PRIVMSG #chaine :GG \u{1F389}\u{1F389} bien joué l'équipe \u{2764}\u{FE0F}",
    "@color=#B22222;display-name=Hugo;id=h8 :hugo!hugo@hugo.tmi.twitch.tv PRIVMSG #chaine :Un message beaucoup plus long que les autres, qui doit forcément passer sur plusieurs lignes dans la colonne du chat, avec des mots variés et de la ponctuation : virgules, points ; et même des « guillemets » !",
    "@color=#zzzzzz;display-name=;id=i9 :ines!ines@ines.tmi.twitch.tv PRIVMSG #chaine :pseudo sans nom affiché et couleur invalide",
    "@badges=moderator/1,partner/1;color=#5F9EA0;display-name=Jules;emotes=354:6-10/25:12-16;id=j10 :jules!jules@jules.tmi.twitch.tv PRIVMSG #chaine :hello 4Head Kappa Καλημέρα",
    "@color=#D2691E;display-name=Kim;id=k11 :kim!kim@kim.tmi.twitch.tv PRIVMSG #chaine :!commande 1234567890 http://exemple.fr/chemin?x=1&y=2",
    "@color=#FF69B4;display-name=Léa;id=l12 :lea!lea@lea.tmi.twitch.tv PRIVMSG #chaine :mot_très_long_sans_espace_qui_ne_peut_pas_être_coupé_proprement_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "@color=#1E90FF;display-name=Moi;id=m13 :moi!moi@moi.tmi.twitch.tv PRIVMSG #chaine :ok",
];

/// Message numéro `i` : les lignes de `LIGNES` à tour de rôle, heure et surlignage fixes.
fn message(i: usize) -> parse::ChatMessage {
    let brut = LIGNES[i % LIGNES.len()];
    let m = parse::parse_line(brut).unwrap();
    let mut c = parse::to_chat_message(&m, Some("moi")).unwrap();
    c.time = format!("{:02}:{:02}", (i / 60) % 24, i % 60);
    c.highlight = i.is_multiple_of(17);
    c
}

/// FNV-1a : empreinte stable d'une suite d'octets (même résultat à chaque exécution et sur chaque PC).
struct Empreinte(u64);
impl Empreinte {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn octets(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

#[test]
fn chat_analyse_identique() {
    let mut h = Empreinte::new();
    for m in (0..LIGNES.len()).map(message) {
        h.octets(format!("{m:?}").as_bytes());
        h.octets(crate::twitch::strip_emoji(&m.user).as_bytes());
        for s in &m.segments {
            if let parse::Segment::Text(t) = s {
                h.octets(crate::twitch::strip_emoji(t).as_bytes());
            }
        }
    }
    assert_eq!(
        h.0, 13_506_866_494_925_185_386,
        "l'analyse des messages a changé"
    );
}
