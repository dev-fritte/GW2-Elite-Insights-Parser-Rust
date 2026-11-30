# Phase 4: Datenextraktor, Stand

Stand 2026-11-30, Branch `phase1-ingest`. Crates: `rust/ei-data`, `rust/ei-api`. Nichts in `rust/ei-data/src/generated` ist von Hand geschrieben.

| Nr. | Arbeitspaket | Stand |
| --- | --- | --- |
| 4.1 | IDs/GUIDs nach Rust-Konstanten | **erledigt**: `tools/gen/Gen-Ids.ps1` |
| 4.2 | Buffs | **erledigt**: C#-Dump per Reflection, `tools/gen/Gen-Buffs.ps1` |
| 4.3 | Mechaniken | **erledigt in Phase 7**: `docs/phase7/mechanics.tsv` mit `tools/gen/Gen-Mechanics.ps1`, die Bedingungen sind als Rust-Code portiert (`docs/phase7/MECHANICS.md`) |
| 4.4 | Schadensmodifikatoren, Instant-Cast-Finder | **deklarativer Teil erledigt**: `tools/gen/Gen-Rules.ps1`; die Delegaten sind nicht extrahiert, siehe unten |
| 4.5 | API-Daten als `rkyv` | **erledigt und gemessen**: Crate `ei-api`, siehe unten |
| 4.6 | CI-Drift-Pruefung | **Job geschrieben, auf GitHub noch nie gelaufen**: `.github/workflows/data-drift.yml` |

## 4.1 IDs und GUIDs

Quelle: `SkillIDs.cs`, `SpeciesIDs.cs`, `EffectGUIDs.cs`, `MarkerGUIDs.cs`. Der Generator liest zeilenweise; jede Deklaration, die er nicht versteht, bricht den Lauf ab, ebenso doppelte Rust-Namen.

| Ausgabe | Anzahl | Gegenprobe (grep im C#-Quelltext) |
| --- | ---: | --- |
| `skill_ids` (`i64`) | 5.827 | 5.794 `public const long` + 33 `internal const long` |
| `species_ids::species` (`i32`) | 136 | `const int` in `SpeciesIDs` |
| `species_ids::target_id` / `minion_id` / `chest_id` | 770 / 253 / 30 | Enum-Mitglieder, Verweise auf andere Mitglieder und Konstanten aufgeloest |
| `effect_guids` | 1.100 | 1.100 `static readonly Guid` |
| `marker_guids` | 32 | 34 Deklarationen, davon 2 `IReadOnlyCollection<Guid>` (Gruppierungen, nicht extrahiert) |

GUIDs sind die 16 Bytes der 32 Hexziffern in Lesereihenfolge, nicht das .NET-`Guid`-Speicherlayout. Beim Einsatz gegen Effekt-Ereignisse muss die Byte-Reihenfolge noch gegen echte Logs geprueft werden; das ist **nicht** geschehen.

`SpeciesIDs` enthaelt zusaetzlich `Vector3`-Truhenpositionen; diese sind nicht extrahiert (kein ID-Wert, Phase 7).

## 4.2 Buffs

Die Buff-Definitionen sind Konstruktoraufrufe mit aufgeloesten Konstanten und Bild-Links. Statt den Quelltext zu parsen, liest `GW2EIParserReference --dump-data <Ordner>` (`DataDump.cs`) alle statischen Buff-Listen per Reflection und schreibt `docs/phase4/buffs.tsv` (Name, ID, Klassifikation, Quellen, Stapelart, Kapazitaet, GW2- und arcdps-Build-Bereiche, Icon-Link). `Gen-Buffs.ps1` erzeugt daraus `BUFFS` (2.372 Eintraege).

Gegenprobe: Der Quelltext enthaelt 2.378 nicht auskommentierte Zeilen mit `new Buff(`; 6 davon (Ingenieur-Kits, `EngineerHelper.cs`) stehen in einem Blockkommentar und sind nicht aktiv. Die Namensmengen von Quelle und Dump stimmen sonst ueberein. Der Plan nannte 2.390 Buffs; die Zahl war eine Schaetzung.

Nicht enthalten: Buffs, die erst zur Laufzeit erzeugt werden (`CreateCustomBuff`), und die Filterung nach Log (`Available(combatData)`, `GetCurrentBuffs`); diese Logik gehoert in Phase 5.

## Warum Mechaniken und Modifikatoren nicht wie Buffs gehen

Mechaniken und Schadensmodifikatoren bestehen zu einem großen Teil aus Delegaten (Bedingungen, Filter, Berechnungen). Delegaten lassen sich nicht als Daten extrahieren, sie müssen als Code portiert werden; extrahierbar ist nur der deklarative Teil.

## 4.4 Schadensmodifikatoren und Instant-Cast-Finder

`GW2EIParserReference --dump-data docs/phase4` (`RuleDump.cs`) liest alle statischen Listen per Reflection (`OutgoingDamageModifiers`, `IncomingDamageModifiers`, `InstantCastFinder`) und schreibt `damage-modifiers.tsv` (987 Zeilen) und `instant-cast-finders.tsv` (663 Zeilen). `Gen-Rules.ps1` erzeugt daraus `DAMAGE_MODIFIERS` und `INSTANT_CASTS` in `rust/ei-data`. Der Quelltext hat rund 1.004 Konstruktoraufrufe für Modifikatoren; die Differenz zu 987 ist nicht geklärt (der Dump liest nur, was in den statischen Listen steht, und zählt jedes Objekt einmal).

Extrahiert sind Name, ID, Quelle, Schadensart, Gewinn je Stapel samt Berechnungsart (mit Parameter), Buff-IDs, Skill, Modus, Build-Bereiche, Flags und Icon; bei den Findern Skill, Ursprung, Abklingzeit, Zeitversatz, Waffentausch, Build-Bereiche und der gesuchte Datensatz (Buff, Schadens-Skill, Effekt- oder Marker-GUID, Minion, Geschoss).

**Nicht extrahierbar sind die Delegaten**, und sie sind der größte Teil der Logik. Die Tabellen zählen sie, damit der Rust-Code weiß, welche Einträge Code brauchen:

| Tabelle | Einträge | rein deklarativ | mit Delegat |
| --- | ---: | ---: | ---: |
| Schadensmodifikatoren | 987 | 745 | 242 (Schadensprüfer, Früh-Ausstieg oder Gewinn-Anpasser) |
| Instant-Cast-Finder | 663 | 114 | 549 (Prüfer oder Aktivierungsbedingung) |

Die Auswertung selbst (Buff-Verlauf am Schadensereignis, Prüfer) ist **nicht portiert**; der Core berechnet weder `damageModifiers` noch die zusätzlichen Zauber der Finder. Das ist der nächste Schritt nach dieser Extraktion.

Grenzen: Gain-Berechner haben nur die Parameter, die als primitive Felder stehen (`ExpectedStacks`, `Cap`, `ConstantGain`). Die 7 Ingenieur-Kit-Finder haben keinen Datensatz in der Tabelle, ihre Zustandsmaschine ist Code. `Available` und `Keep` (nach Build, Modus und Log) sind Laufzeitlogik und noch nicht portiert.

## 4.5 API-Daten als rkyv

Crate `rust/ei-api`: `build.rs` liest `SkillList.json` und `TraitList.json` aus dem Content-Ordner des C#-Parsers (12,7 MB), behält die Felder, die der Parser liest (`Skill`, `Trait`; dazu die vorberechneten Flags `can_heal`, `not_auto_attack`, `tethered_ally` aus `SkillItem`), sortiert nach ID und schreibt ein `rkyv`-Archiv (1,2 MB), das ins Programm eingebettet wird. `Api::open` prüft es einmal und liest es dann ohne Kopie; die Suche ist eine Binärsuche.

Messung (`cargo run --release -p ei-api --example startup -- <Content> 21`, Median von 21 Läufen, dieser Rechner):

| Schritt | Zeit |
| --- | ---: |
| Beide JSON-Dateien lesen und in Records mit denselben Feldern parsen (`serde_json`) | 18,9 ms |
| Archiv öffnen (geprüft) | 0,26 ms |
| 100.000 Suchen | 1,3 ms |

Das ist etwa der Faktor 70, absolut aber nur rund 19 ms je Start. Der Core liest bisher nur `MapList.json` und `SpecList.json` (345 KB, nicht gepackt); `ei-api` ist noch von keinem anderen Teil eingebunden, weil die JSON-Ausgabe (Skill- und Buff-Karten) fehlt. Die Auswahl der Felder ist nur durch Tests und die Zähler (4.772 Skills, 999 Traits) belegt, nicht gegen C#-Ausgaben.

## 4.6 Drift-Prüfung

`.github/workflows/data-drift.yml` führt den Dump und alle Generatoren aus und bricht ab, wenn `docs/phase4` oder `rust/ei-data` danach vom Eingecheckten abweichen. Er läuft bei Änderungen am C#-Quelltext, am Extraktor und an den Generatoren sowie wöchentlich. Lokal ist die gleiche Abfolge ohne Abweichung gelaufen (keine geänderten Dateien). Auf GitHub ist der Job **noch nie gelaufen**; ob die Zeilenenden auf `windows-latest` gleich bleiben, ist nicht geprüft.
