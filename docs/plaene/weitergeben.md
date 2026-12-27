# Fotos weitergeben (#115, #116, #117, #118) und Live-Fotos (#121)

## Context

Ein Foto verlässt Lichtkasten heute nur über Export oder Herausziehen (#72). Dazu kommen Kopieren, das Teilen-Menü von macOS, der Nextcloud-Freigabelink und die Übergabe an Instagram. Live-Fotos sollen in der Einzelansicht in Schleife laufen und im Raster schon beim Auswählen.

Alle fünf Tickets haben User Story und Akzeptanzkriterien; sie gelten unverändert. Nicht dabei: #119 und #120 (Einsortieren).

**Von Dir entschieden**
- #117 geht über den Server. Der Nextcloud-Client für den Mac öffnet keinen lokalen Zugang und prüft die Signatur jedes Programms, das sich verbindet.
- #118 kommt mit hinein.
- #121: Die Schleife ist stumm, der Ton lässt sich einschalten.

**Änderung an CLAUDE.md** („Nicht Teil der App“): Übergeben an das System, die Zwischenablage oder eine Website ist erlaubt. Lichtkasten lädt selbst nichts hoch. Einzige Anmeldung ist die freiwillige an der eigenen Nextcloud, nur für Freigabelinks.

## Änderungen

### 1. #121 Live-Fotos
- `SingleView.svelte`: Das Video bekommt `loop`. Knopf und L starten und stoppen, Blättern beendet (gibt es schon). Während es läuft, steht neben „Live-Foto“ ein Ton-Knopf. Der Ton ist zuerst aus; die Wahl gilt bis zum Beenden der App.
- `PhotoGrid.svelte`: Klick oder Pfeiltaste spielt das zuletzt gewählte Foto einmal stumm ab, nach 400 ms Pause (vorhandenes `HOVER_MS`). Lief es unter dem ruhenden Zeiger schon, startet der Klick es nicht neu. Bei „Bewegung reduzieren“ startet durch die Auswahl nichts.
- Die Entscheidung „abspielen oder nicht“ als reine Funktion mit Tests in `src/lib/view/motion.ts`.

### 2. #115 Kopieren
- Neues `src-tauri/src/handover.rs`: bereitet die Dateien für Kopieren und Teilen vor und nutzt dafür `files_for` aus `drag.rs` (bearbeitete Fotos als JPEG im Cache).
- Unbearbeitete Fotos kommen als APFS-Klon in den Cache, damit „Bewegen“ im Finder (⌥⌘V) nie das Original trifft. Auf Platten ohne Klon (extern, Netz) wird das Original übergeben, statt große Dateien zu kopieren; dort würde ⌥⌘V das Original verschieben.
- In die Zwischenablage kommen Datei-URLs, bei einem einzelnen Foto zusätzlich das Bild selbst.
- `menu.rs`: eigener Eintrag „Kopieren“ (⌘C) statt des vordefinierten, wie bei „Alles auswählen“. Bei Textfeld, markiertem Text oder anderem Fenster löst Rust das normale `copy:` von macOS aus.
- Eintrag im Kontextmenü (`photoEntries` in `+page.svelte`), kurzer Hinweis nach dem Kopieren.

### 3. #116 Teilen
- `NSSharingServicePicker` in `handover.rs`, Feature `NSSharingService` in `Cargo.toml`.
- Knopf „Teilen“ im Kopf von Raster und Einzelansicht, dazu „Teilen …“ im Kontextmenü. Das Menü öffnet sich am Knopf oder am Zeiger.
- Windows und Linux: Knopf und Eintrag erscheinen nicht.

### 4. #118 Instagram
- Eintrag „Auf Instagram posten …“ für ein Foto: legt es mit Bearbeitungen als JPEG in die Zwischenablage, öffnet instagram.com im Standardbrowser und nennt den nächsten Handgriff.
- **Zuerst prüfst Du mit Deinem Konto**, ob Einfügen oder Hineinziehen klappt. Der Hinweistext richtet sich danach. Klappt beides nicht, halte ich an und melde mich.

**Ergebnis:** Hineinziehen klappt, Einfügen nicht. Der Befehl legt deshalb
nichts in die Zwischenablage, sondern öffnet die Website und sagt, dass das
Foto hineingezogen wird. Bearbeitungen kommen über das Herausziehen mit (#72).

### 5. #117 Freigabelink
- Neues `src-tauri/src/nextcloud/` (Erkennen, Anmelden, Freigeben).
- **Erkennen:** Der Ordner liegt unter `~/Library/CloudStorage/Nextcloud-…` oder ein übergeordneter Ordner enthält `.sync_*.db`. Nur dann erscheint „Freigabelink kopieren“, für Fotos und für Ordner in der Seitenleiste (`FolderTree.svelte`).
- **Anmelden:** beim ersten Mal ein Dialog mit der Serveradresse (vorausgefüllt, wenn erkennbar), dann Nextclouds Anmeldung im Browser (Login Flow v2). Das App-Passwort liegt im Schlüsselbund, Adresse und Name in `state.json`. Nur `https`.
- **Richtige Datei:** Pfad auf dem Server suchen und bei Fotos die Größe vergleichen. Ohne eindeutigen Treffer kein Link, sondern eine Meldung.
- **Freigeben:** vorhandenen öffentlichen Link ohne Passwort wiederverwenden, sonst einen neuen nur zum Ansehen anlegen. Der Hinweis sagt, dass jeder mit dem Link das Foto oder den Ordner sieht, und bei bearbeiteten Fotos, dass er das Original zeigt.
- **Trennen:** unter Einstellungen → Datenschutz; widerruft das App-Passwort auf dem Server und löscht es aus dem Schlüsselbund.
- **Meldungen:** nicht erreichbar, Teilen nicht erlaubt, Server verlangt ein Passwort, noch nicht synchronisiert, Anmeldung abgelaufen. „Client läuft nicht“ aus dem Ticket entfällt, weil der Client nicht gebraucht wird; das vermerke ich im Ticket.
- Neue direkte Abhängigkeiten `reqwest` und `security-framework` (beide schon indirekt dabei), danach `check-licenses.sh` und `make-notices.sh`.
- Google Drive und OneDrive bleiben draußen: Sie bräuchten eine eigene Anmeldung.

## Vorgehen

Reihenfolge wie oben, je Ticket erst Status „In progress“, dann Commits auf `main`, der letzte mit `Closes #N`, danach fetch, rebase, push:

1. `[#121] feat(live): loop in the single view, play on selection in the grid`
2. `[#115] feat(share): copy photos to the clipboard`
3. `[#116] feat(share): share through the macOS share menu`
4. `[#118] feat(share): hand a photo to the Instagram website`
5. `[#117] feat(nextcloud): …` in drei Schritten: Erkennen und Anmelden, Link kopieren, Trennen

Scheitert #118 oder #117 am Test mit Deinem Konto, bleibt das Ticket offen; die anderen sind davon unabhängig.

## Test

- `cargo test`, `npm test`, `npm run check`. Neue Tests für Klon und bearbeitete Kopie, Abspiel-Entscheidung, Ordnererkennung, Pfadsuche und Freigabe gegen einen nachgestellten Server (vorhandener Link, 403, Passwortpflicht, falsche Größe).
- In „Lichtkasten (dev)“ (`scripts/dev.sh`): ⌘C mit einem, mehreren und bearbeiteten Fotos, eingefügt in Mail, Nachrichten, Notizen und Finder; ⌘C im Suchfeld; Teilen-Menü an Knopf und Zeiger; Live Photo und Motion Photo in Raster und Einzelansicht; hell und dunkel, Deutsch und Englisch.
- Auf Port 1774 läuft schon ein Dev-Server, vermutlich Deiner. Ich beende ihn nicht und baue keinen Testcode in den Quelltext ein, solange er läuft.
- **Von Dir:** instagram.com, eine Sendung per AirDrop oder Nachrichten, Anmeldung und Freigabelink an Deinen beiden Nextclouds (synchronisierter Ordner und CloudStorage).

## Doku

Je im selben Commit: `README.md` (Bedienung, Privacy, Satz „no cloud, sync, account or sharing“), `docs/entwicklung.md`, `CLAUDE.md` (mit #116, erweitert mit #117), Texte in `de.json` und `en.json` nach `docs/sprache.md`. Dieser Plan kommt nach `docs/plaene/weitergeben.md` und wird in den Tickets verlinkt.

## Deploy

Keiner. Ein Release gibt es nur auf Deinen Auftrag; die Änderungen kommen auf die Liste für die nächste Version.

## Offene Fragen

Keine vor dem Start. Zu #118 brauche ich unterwegs Dein Testergebnis von instagram.com.
