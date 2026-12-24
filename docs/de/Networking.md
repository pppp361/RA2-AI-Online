---
layout: default
title: Lokale Modellpartien und LAN
lang: de
---

# Lokale Modellpartien und LAN

RA2 AI Online 1.0 basiert auf VERA 0.4.9. Die [ursprüngliche Netzwerkspezifikation](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/de/Networking.md) beschreibt die historische Architektur. Diese Fassung unterstützt lokale Partien und LAN. Internet-Lobby, Kontoanmeldung und Spielvermittlung sind entfernt. Prüfe die Kompatibilität anderer Versionen.

## Verbindungsaufbau <a id="current-production-path"></a>

Im Gefecht meldet jede MCP-Sitzung einen Platz an. Der Mensch wählt Karte und Teams und startet die Partie. Die lokalen Prozesse prüfen die Einladung über die TCP-Loopback-Adresse und tauschen Befehle über UDP aus. Nur ausgewählte Modelle erhalten einen eigenen Spielprozess. Das LAN-Menü verwendet IPv4 und eigene Räume für menschliche Spieler.

### Diagnosewiederholungen <a id="diagnostic-replays"></a>

Eine Wiedergabe unter `replays/` benötigt eine kompatible Version, dieselbe Karte und passende Regeln. Prüfe vor der Weitergabe die Chatnachrichten.

### Versionsabgleich <a id="build-check"></a>

`shell_network_setup::agreement::version()` kombiniert die Spielversion mit `VERA20K_NETWORK_BUILD`. Host und Gast vergleichen die Kennung bei der Aufnahme in den Raum. Ein abweichender Build führt zur Ablehnung mit Grund 8.

### Zimmerregeln <a id="room-rules"></a>

Der LAN-Envelope trägt zwei unabhängige Geschwindigkeitswerte. `current_speed` gilt für die Live-OptionsClass des Gastes (`0x005E4DE1`). `game_speed` liefert die Setup-Trackbar (`0x005E4E01`) und die beim Start in das Spiel kopierte Geschwindigkeit (`0x005E74AA`). Der serienmäßige Nachrichtenkörper lässt die Geschwindigkeit weg, sodass keiner der beiden Werte einen zweiten Drahtbesitzer erwirbt.

Der Host legt die Regeln im LAN-Raum fest. Die Teilnehmenden prüfen beim Start die übermittelten `body.room.options.host_rules`, die Regelübersicht und die Kartendaten.

Das [Ares setting](ares.md#the-ares-setting) des Spielers (`[VERA] Ares=` oder das `[Settings] Ares=` einer Startdatei) ist keine Raumregel: Wie beim Mod liest jedes Spiel es beim Start und spielt sein eigenes. Der Regel-Digest zählt sie nur dort, wo sie entscheidet, welches Spiel geöffnet wird (`AresSetting::where_it_decides`, `ProcessAssets::agreed_ares_setting`). Bei **Ein** wird jedes Spiel zum Ares-Spiel, und der Digest erhält das Byte, das ein eingebundenes `ares.mix` hinzufügt — es sei denn, Auto bindet `ares.mix` ebenfalls ein (etwa ein ausgewählter Mod mit einer erreichbaren Kopie). Bei **Aus** kommen eigene Wörter hinzu, aber nur dann, wenn Auto `ares.mix` einbinden würde oder die Regeln des Spiels (der Rules-Stamm, die LANGRULE eines Mods) einen Ares-Schlüssel enthalten, den Aus daran hindert, Ares einzuschalten. Auto, und eine Einstellung, die das Spiel öffnet, fügt nichts hinzu: Ein Spieler, der auf „Aus“ eingestellt ist, spielt das ursprüngliche Spiel mit Spielern, die auf „Auto“ eingestellt sind, und einer, der auf „Ein“ eingestellt ist, spielt einen Mod, der `ares.mix` mitbringt. Ein Spieler, dessen Einstellung das Spiel entscheidet, wird im Raum abgewiesen und der Text des Spiels nennt die Einstellung (`agreement::own_changes_text`). Aus verhindert auch, dass die Ares-Taste eines Modus oder einer Karte Ares einschaltet, was kein Raum weiß, bevor das Spiel geladen wird: Jedes Spiel fügt den Regeln, die sein Start bestätigt, hinzu, ob Ares in dem von ihm geladenen Spiel spielt (`agreement::start_rules`), sodass diese Spieler zu Beginn abgelehnt werden, und das auf Aus eingestellte Spiel benennt seine Einstellung dort (`agreement::start_changes_text`). Die Spiele der anderen Spieler können nicht sagen, warum und sagen nur, dass ein anderes Spiel anders ist. Es wird nichts Neues ausgetauscht. Ein Spiel von davor ist eine andere Version und wird von der Build-Prüfung zuerst abgelehnt; bei einem Rollback wird die Einstellung selbst erneut verglichen, bei einem Rollback nach der Einstellung wird „none“ angezeigt und „Auto“ abgespielt.

Die Launcher-Probe und der Raum vergleichen, ob die Startregeln Kratos ermöglichen. Der benannte Regelteil ist `settings.kratos: true`. Wenn Kratos ausgeschaltet ist, behalten sowohl die Vereinbarungsbytes als auch die Regelteile ihre vorherige Form. Der letzte Start vergleicht auch das geladene Szenario, wodurch sich die teilnahmeberechtigte Infanterie und ihre Kunst ändern können. Der Client nennt Kratos, wenn es aktiv ist. Ältere Lobbys können die optionalen Anmeldedetails `kratos` ignorieren. Ältere Clients und ein zurückgesetzter Client behalten die vorhandenen Versions- und Regelprüfungen bei; eine Nichtübereinstimmung verhindert den Start.

NPatch folgt derselben Regel, mit seiner Starteinstellung wie seiner Datenantwort. Die Regelteile sind `settings.npatch` (irgendeine NPatch-Funktion oder -Korrektur spielt) und `settings.npatch_fixes` (die NPExt-Korrekturketten spielen); `settings.ini.VERA.NPatch` trägt den VERA.INI-Wert, den ein Launcher kopiert. Die Startvereinbarungsbytes tragen dieselben zwei effektiven Antworten. Ein Spiel ohne NPatch und mit Auto fügt keine hinzu und behält die vorherige Form. On und Off werden über das verglichen, was die Startregeln spielen; eine Karte oder ein Modus, die die Antwort ändern, werden beim Start des geladenen Matches verglichen. Ein gemischter Raum mit einem Build ohne NPatch-Einstellung wird von der Build-Prüfung abgelehnt, und ein Rollback liest seine alte reine Datenantwort.

Phobos folgt derselben Regel, mit seiner Starteinstellung wie seiner Datenantwort. Der Regelteil ist `settings.phobos` (Phobos spielt in den Startregeln), und `settings.ini.VERA.Phobos` trägt den VERA.INI-Wert, den ein Launcher kopiert. Der Teil lässt `settings.phobos` weg, während Phobos aus ist, wie bei einem Spiel ohne Schalter; die vereinbarte INI nennt die Einstellung immer. Der `Vera-Changes`-Header nennt `phobos: true`, wenn die Startregeln es spielen, und ein Modus oder eine Karte, die es einschaltet, wird beim Start des geladenen Matches wie bei Kratos genannt. Die Antwort selbst stammt aus denselben Regeln, demselben Modus und derselben Karte, die jeder Spieler lädt, sodass ein Build ohne neues Startfeld zu einer Antwort kommt. Ein gemischter Raum mit einem Build ohne Phobos-Einstellung wird von der Build-Prüfung abgelehnt, und ein Rollback liest seine alte reine Datenantwort.

### Zuschauen <a id="watching"></a>

Der Mensch spielt in lokalen Modellpartien aktiv mit. Die Internet-Zuschauerfunktion entfällt. Gespeicherte Wiederholungen können lokal abgespielt werden.

### Mehrspieler-Kampagnenräume <a id="multiplayer-campaign-rooms"></a>

Wählen Sie in den Modus- und Kartensteuerungen des Raums eine installierte Serie und Bühne aus. Der Host legt den Schwierigkeitsgrad fest und weist jeder Spielverbindung eine bestimmte Rolle zu. Clients überprüfen die minimale und effektive maximale Spieleranzahl der Bühne und stellen dann die gleichen Hausbindungen, Regelrichtlinien und Kontrollzuschüsse zusammen. Das effektive Maximum berücksichtigt auch die Anzahl der Rollen und die Raumkapazität. Da es keine Rollen gibt, stellt `[Basic] Player` der Karte ein spielendes Haus zur Verfügung. Die Spielquellen werden in der kanonischen Reihenfolge der Spielernamen aufgeführt. Rollen, die sich ein Haus teilen, behalten separate Quellennummern und Zuteilungen. Ein Beobachter hat keine Rolle und besetzt kein Haus. [Campaign authoring, local checks and setup](campaign-manifest.md)

#### Optionen und Zulassung

LAN sendet `ExtendedOptions { agreement, current_speed, game_speed, admissions, body }` unter dem vorhandenen Raumumfang, `SessionScope { epoch, revision }`. Der Gast überprüft den Build in `agreement`, bevor er den getaggten Text dekodiert. Der akzeptierte Nachrichtenkörper ersetzt die älteren Optionen für diesen Bereich.

| Feld | Bedeutung |
| --- | --- |
| `current_speed` | Wert, der bereits vom Host angewendet wurde. Der Gast wendet es bei Annahme der Optionen an. |
| `game_speed` | Richten Sie den Trackbar-Wert ein. Das Match nimmt diesen Wert beim Start an. |
| `admissions` | Vorhandene LAN-Peer-Zulassungsidentitäten. |
| `body.kind="stock"` | Retail-datensatz `room` und optionaler Datensatz `random_map`. |
| `body.kind="campaign"` | Autor `room` und Host `seed`. |

Der Kampagnenraum trägt `series`, `stage`, `manifest_sha256`, `map_sha256`, `effective_map_digest`, `attempt`, `player_limit`, `difficulty`, `playing_sources` und `carry_over`. Eine Spielzeile enthält `player` und `role`. Spieler und Beobachter rekonstruieren aus installierten Inhalten. Der Manifest-Digest deckt die genauen `campaign.ini`-Bytes ab, der Map-Digest deckt die genaue Map-Datei ab und der effektive Map-Digest deckt die analysierte Map ab, nachdem INI sie einschließt. Der Launcher vergleicht diese Beweise, bevor er den Start zulässt.

#### Phasenwechsel

`MatchSession::NetworkPhase` verwaltet Abstimmung und Phasenwechsel in einer LAN-Kampagne. Modellplätze stehen im lokalen Gefecht zur Verfügung.

## Natives Verhalten und absichtliche Grenzen

Die folgenden Hinweise beschreiben die ursprünglichen LAN-Protokolle.

- Ereignispakete verwenden die nativen Layouts und persistenten Komprimierungscaches von `64B4D0`, `64B660` und `64BDD0`. Die Paketgrenze lehnt ein semantisches Ereignis ohne einen unterstützten Rohbefehlsproduzenten ab, anstatt eine Drahtform zu erfinden. Im LAN beginnt jedes Paket, einschließlich FRAMESYNC-Prüfungen, mit VERAs `VCM\x01` und einer Little-Endian-U64-Befehlsgrenze innerhalb der nativen 558 Bytes, und ein Empfänger lehnt ein Paket ohne diese ab (`net::event_packet`). VERAs eigene Aufzeichnungen, die LAN-Pakete und Online-Batches gleichermaßen übertragen, sind in `sim::command` angeordnet: 0x30 bezahlte Superwaffe, 0x31 Bunkerauswurf (immer noch entschlüsselt, sodass ältere Aufzeichnungen abgespielt werden; keine Eingabe sendet sie), 0x32 Produzentenzyklus und 0x33 explizite Ziel-Haus-Wirtschaftsordnung; Datensatz 0x34 trägt eine Client-Modul-Nachricht mit einem Quellbyte, einem Längenbyte und einem 96-Byte-Datenfeld. Der 0x33-Nachrichtenkörper ist ein natives House-Slot-Byte, ein inneres Wirtschafts-Opcode-Byte und 21 Bytes innere Nutzlast ohne Auffüllung. Der Ereignisheader authentifiziert weiterhin die ausstellende Quelle. Die Simulation erfordert die vollständige Kontrolle über das Ziel. Gewöhnliche Produktions-, Platzierungs- und Superwaffenaufzeichnungen nutzen weiterhin das primäre Haus der Quelle. Die Build-Prüfung lehnt Peers mit älteren Codecs vor der Wiedergabe ab.
- `649CA0` spiegelt die lokale OutList, bevor sie gesendet wird. Sendefehler machen die Spiegelung nicht rückgängig. Die erreichten nativen Warte- und Wiederherstellungspfade entscheiden darüber, was als nächstes passiert. Transportwarteschlangen behalten Bytes, keine Spielentscheidungen.
- Private und globale Verbindungen teilen sich den Sende-/Wiedergabeseigentümer `48C3E0`. Globale Zulassung und FIFO-Ruhestand bewahren das Verhalten von `53FCB0`, `53FF10` und `5400D0`.
- Gewöhnliche Bestätigungen verwenden den primären Socket auch nach dem Empfang über einen alternativen Socket. Die native Ausnahme ist die separate CDEF-Router-Anbindung, die hier nicht implementiert ist.
- Rohe UDP-Sendeversuche folgen `7B23B0`/`7B3AA0`: Bei harten Fehlern bleibt der genaue FIFO-Kopf erhalten; CouldBlock gibt diesen groben Versuch auf. Der zuverlässige Besitzer kontrolliert weiterhin den Wiedergabesversuch. Tragbare Abfragen bieten Schreibmöglichkeiten anstelle von Win32-Ereignissen.
- Das LAN-Pre/Post-GO-Timing behält die unterschiedlichen Host- und Gastpfade bei, einschließlich bedingter primär-globaler Antwortzeit-Lesevorgänge und vorzeichenbehafteter versus vorzeichenloser Arithmetik. Der Abschluss von Guest GO gibt dem primären globalen Kanal sein separates Timing. Nachdem die Gameplay-Peers installiert wurden, wählen Sie `52EA18`/`52EA4F` unabhängige private und primär-globale Wiedergabesintervalle aus.
- Die erste erfolgreiche Spielersperre setzt den Antwortverlauf über den gemeinsamen `48BAA0`-Eigentümer zurück. Dadurch bleiben ausstehender Datenverkehr, ursprüngliche Sendezeitstempel, Sequenzzähler und Empfangsverlauf erhalten. Die periodische Reset-Planung von WOL und seine zusätzlichen Kanäle bleiben außerhalb des aktuellen LAN-Pfads.
- Bei normalen Wartevorgängen wird das private Antwortmaximum von `542450` verwendet. Der primär-globale Bestätigungsverlauf ist ausgeschlossen. Der native optionale Zusatzkanal beim Manager `+50` bleibt eine nicht implementierte Abhängigkeit.
- Das Namensfeld umfasst 19 Bytes und ein Abschlusszeichen. Der Absender wird über seinen Endpunkt im Raum identifiziert.
- Die Farbnummern 0 bis 7 stehen für die acht ursprünglichen Farben. 8 ist für Beobachter vorgesehen. 9 bis 30 bezeichnen [weitere Farben](skirmish-colors.md).
- Der LAN-Chat in der Lobby und den Setup-Räumen trägt die feste Chat-Farbe von gamemd, `0x0000F0F0` (`5DE360`), nicht die Farbnummer des Spielers; der Match-Chat trägt die Nummer und der Punktebildschirm des Koop-Teams die feste Farbe. Unterschiedliche Bauten treffen nur in der Lobby aufeinander, wo ältere bereits die feste Farbe geschickt haben; Sie zeigen die Zeilen anderer als `name: text` und ihre eigenen Lobby-Zeilen zweimal an. Das Paket ist unverändert.
- Setup Back behält den Transportverlauf während eines Lobbybesuchs bei. Bei einem erneuten Besuch nach dem Spiel werden Warteschlangen, Sequenzverlauf, Beobachtungen und Lobby-Timing zurückgesetzt, während die Port-Socket-Anbindungen erhalten bleiben. Ein zurückkehrender Gast wartet auf die Discovery-ID des zugelassenen Hosts. Spiele mit demselben Namen behalten ihre eigene Werbung.
- Die Lobby listet höchstens 64 beworbene Spiele auf und speichert höchstens 256 Spielerbeobachtungen sowie höchstens 4 Spiele und 8 Beobachtungen von einer IPv4-Adresse. Während eine Liste (oder der Anteil einer Adresse) voll ist, wird ein neuer Absender ignoriert, bis ein aufgelisteter Absender den Versand einstellt und abläuft. Die aufgelisteten Zeilen werden ständig aktualisiert.
