# Fotos nach Inhalt suchen (#84)

## Ziel

In der Suchleiste „Hund“, „Strand“ oder „Schnee“ eingeben und die passenden
Fotos finden, ohne sie vorher verschlagwortet zu haben. Wie bei den
Gesichtern bleibt alles auf dem Mac.

## Entscheidungen

**Apples Bilderkennung (Vision) statt eines eigenen Modells.**
`VNClassifyImageRequest` ist Teil von macOS: kein Download, keine
Lizenzfrage, schnell (rund 30 ms pro Foto bei 512 px) und auf dem Gerät.
Das Ticket nannte ursprünglich ein heruntergeladenes Modell mit fester
SHA-256. Das entfällt, weil nichts heruntergeladen wird. Der Preis dafür:
eine feste Liste von 1.303 Begriffen (englische Kennungen wie `dog`,
`beach`, `snow`) statt freier Beschreibungen wie „roter Ballon“, und nur
unter macOS. Windows und Linux finden vorerst nichts (#33).

**Welche Begriffe ein Foto bekommt.** Vision gibt für jeden Begriff eine
Konfidenz und eine Genauigkeitskurve. Behalten wird ein Begriff, wenn er
bei 90 % Genauigkeit noch Treffer liefert
(`hasMinimumRecall(0.01, forPrecision: 0.9)`, Apples Vorschlag für
„lieber zu wenig als falsch“). An 16 Fotos aus einer echten Sammlung
verglichen: Diese Regel ergab passende Begriffe wie „sky cloudy
sunset_sunrise“. Die Regel für hohe Trefferquote brachte bei fast jedem
Foto „timepiece dial money“ dazu. Oberbegriffe liefert Vision selbst mit:
Zu `dog` gehören `canine`, `mammal` und `animal`.

**Deutsch und Englisch.** `src/lib/search/labels-de.txt` ordnet jeder
Kennung deutsche Namen und Synonyme zu (`dog: Hund, Hunde`). Die Datei ist
von Hand übersetzt und eingecheckt. Die englischen Namen ergeben sich aus
der Kennung selbst (`sunset_sunrise` wird zu „sunset sunrise“).
Der Rust-Test `the_german_table_has_every_label` fragt Vision nach den
Kennungen der laufenden macOS-Version und prüft, dass die Tabelle jede
genau einmal hat.

**Treffer.** Ein Suchwort trifft einen Begriff, wenn ein Wort seines Namens
mit dem Suchwort beginnt („stra“ findet Strand) oder das Suchwort der Name
mit einer Pluralendung ist (e, n, s, en, er, es, se: „Hunde“ findet Hund,
„dogs“ dog, aber „card“ nicht car). Erst ab zwei Buchstaben. Groß- und
Kleinschreibung sowie Akzente zählen nicht, wie in der übrigen Suche.

**Nur im Cache.** Die Begriffe liegen in der Tabelle `labels` des Index,
mit Größe und Änderungszeit der Datei. Nichts davon kommt in die
Begleitdateien: Es ist abgeleitet, jederzeit neu berechenbar und keine
Angabe der Person. Wird der Cache gelöscht, erkennt die App die Fotos neu.

**Welche Fotos.** Alle, die der Index kennt: der offene Ordner zuerst, dann
gemerkte und letzte Ordner und die Fotoordner. Videos nicht.

**Im Hintergrund.** Ein eigener Thread mit niedriger Priorität (wie bei den
Gesichtern) geht die noch nicht erkannten Fotos durch. Die Einstellung
zeigt den Fortschritt. Neue Begriffe kommen über `index://updated` in den
offenen Ordner.

**Standardmäßig an.** Wie in Apple Fotos. Abschaltbar unter Einstellungen ›
Datenschutz. Ausschalten löscht die Begriffe aus dem Cache.

## Umsetzung (Commits)

1. Dieser Plan
2. Rust: `labels/` (Vision, Index-Tabelle, Worker, Befehle), Begriffe in
   Ordnern, Alben und Sammlungen
3. Begriffstabelle und Suche in der Oberfläche
4. Einstellung, Fortschritt, README

## Offene Fragen

Keine. Später möglich: Begriffe in der Infoleiste zeigen oder als
Vorschläge in der Suchleiste.
