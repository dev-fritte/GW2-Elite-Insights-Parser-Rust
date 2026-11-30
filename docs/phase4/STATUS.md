# Phase 4: Datenextraktor, Stand

Stand 2026-11-30, Branch `phase1-ingest`. Crates: `rust/ei-data`, `rust/ei-api`. Nichts in `rust/ei-data/src/generated` ist von Hand geschrieben.

| Nr. | Arbeitspaket | Stand |
| --- | --- | --- |
| 4.1 | IDs/GUIDs nach Rust-Konstanten | **erledigt**: `tools/gen/Gen-Ids.ps1` |
| 4.2 | Buffs | **erledigt**: C#-Dump per Reflection, `tools/gen/Gen-Buffs.ps1` |
| 4.3 | Mechaniken | **erledigt in Phase 7**: `docs/phase7/mechanics.tsv` mit `tools/gen/Gen-Mechanics.ps1`, die Bedingungen sind als Rust-Code portiert (`docs/phase7/MECHANICS.md`) |
| 4.4 | Schadensmodifikatoren, Instant-Cast-Finder | Tabellen erledigt (`tools/gen/Gen-Rules.ps1`); Auswertung der Modifikatoren für Buffs auf Spieler und Gegner portiert (99,2 % identisch), Instant-Cast-Finder zu zwei Dritteln (rund 430 von 663), die Delegaten nicht, siehe unten |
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

**Auswertung (Stand 2026-11-30, `rust/ei-core/src/damage_mods.rs`):** portiert sind die ausgehenden Modifikatoren der Arten `BuffOnActor` und `BuffOnFoe` des Spielers selbst (ohne Minions), deren Regeln vollständig in der Tabelle stehen (kein Schadensprüfer, kein Früh-Ausstieg, kein Gewinn-Anpasser, keine `FromDst`/`FromSrc`-Sonderformen). Der Stapelwert kommt wie in `BuffGraph.GetBuffStatus` aus der Segmentsuche mit geschlossenen Segmenten; die abgeleiteten Graphen "Anzahl Boons" (-3) und "Anzahl Zustände" (-4) werden aus den simulierten Buffs gebildet (`MergePresenceInto`). Alle übrigen Einträge (Zähler, Verbraucher, Prüfer, Minions, Absorbiert) sind nicht berechnet und im Ergebnis als `unsupported` vermerkt. Eingehende Modifikatoren fehlen, ebenso Phasen außer dem ganzen Kampf.

Messung (`ei-parity ... --damage`, 103 Logs, Vergleich mit `damageModifiers` und `damageModifiersTarget` der ersten Phase; Treffer, Gesamttreffer, Gewinn auf 0,0015 und Gesamtschaden):

| Umfang | verglichen | Abweichungen |
| --- | ---: | ---: |
| Spieler, alle Gegner | 5.737 | 45 |
| Spieler je Ziel | 16.346 | 7 |
| Boon-Graph der Spieler (`boonsStates`) | 950 | 2 |
| Zustands-Graph der Spieler (`conditionsStates`) | 950 | 0 |

Der erste Stand hatte 214 und 196 Abweichungen. Gefunden wurden drei Ursachen im Aufbau der Graphen, die an Treffern auf Segmentgrenzen und an der Binärsuche hängen:
- C# legt je Buff ein erstes Segment `(Logstart, Beginn des ersten Stapels, 0)` an, auch mit Länge 0; `FuseSegments` entfernt nur Segmente mit Beginn nach dem Ende. Mein erster Aufbau über Wertwechsel ließ diese Segmente weg und veränderte so die Suchpfade.
- Die Graphen "Anzahl Boons" und "Anzahl Zustände" werden mit `MergePresenceInto` in der Reihenfolge der Buffs gemischt, und der Zeitbereich des Ergebnisses hängt vom ersten Buff ab. Die Reihenfolge ist die des ersten Datensatzes des Buffs beim Agenten (`BuffResult::first_seq`), nicht die der ID.
- Ein leerer Graph (Gegner ohne Boons) ist nicht "voll".

Rest: 40 der 45 Abweichungen liegen in Logs mit zusammengeführten Zielen (Deimos, Xera, McLeod, Spukende Statue), wo das Gegnerziel in C# ein anderer Agent ist als im Core (bekannter Punkt der Zielliste, Buffs auf Gegner sind dort nicht verglichen). Zwei Einträge (Ankka, Spieler Traia Seelendieb: Verderbnis, Buff 62653) berechnet der Core, das Referenz-JSON hat sie nicht; Ursache nicht gefunden. Die zwei Boon-Graphen mit Unterschied (10 ms und 2 ms) sind die bekannten Fälle der Heilungs-Logik. Die Behandlung gleicher Zeitpunkte ist gesichert: Wählt man bei einem Treffer genau auf einer Segmentgrenze stets das frühere oder das spätere Segment, steigen die Abweichungen auf über 2.900.

**Instant-Cast-Finder (Stand 2026-11-30, `rust/ei-core/src/instant_casts.rs`):** portiert sind `BuffGainCastFinder`, `DamageCastFinder`, `EffectCastFinder`, `EffectCastFinderByDst`, `MinionCommandCastFinder` und `MinionSpawnCastFinder`, deren Prüfer alle von Hilfsmethoden in C# stammen und in der Tabelle stehen (`Check`: Spezialisierung oder Grundberuf von Quelle, Ziel oder Effekt-Umgebung, ein zweiter Effekt desselben Aufrufers zur selben Zeit oder am selben Ort, "Effekt ist um einen Agenten"), mit und ohne Minions (Aufrufer ist dann der letzte Meister). Der Dump benennt die Prüfer über den Namen der Methode, die das Lambda erzeugt hat, und die eingefangenen Werte (`CheckerList`, `EnableList`); inline geschriebene Lambdas (`.cctor`) bleiben `Check::Other` und damit nicht portiert. Aktiv sind die allgemeinen Finder, die der Grundberufe und die der Spezialisierungen der Spieler; sie gelten für alle Aufrufer des Logs, verglichen werden die Spieler. Die Abklingzeit rechnet je Aufrufer in Datensatzreihenfolge, die Zeit ist Ereigniszeit plus Versatz.

Messung (`ei-parity ... --damage`): Die Zauber der Länge 0 in `rotation` des C#-JSON (nur im Kampf, Zeit von 0 bis zur Dauer) gegen die Casts des Cores, nur für Skills, bei denen **jeder** aktive Finder portiert ist.

| Stand | portierte Finder | verglichen (Spieler x Skill) | Abweichungen |
| --- | ---: | ---: | ---: |
| nur Standardprüfer | 211 | 1.882 | 4 |
| mit benannten Prüfern, Minions, Effekt nach Ziel | rund 344 | 3.283 | 25 |
| mit Minion-Befehl und Minion-Spawn | rund 430 | 3.384 | 18 |

Der Minion-Befehl-Finder (`MinionCommandCastFinder`) ist ein Buff-Gewinn-Finder für den Buff 59536 beim Minion einer bestimmten Art mit Meister; Aufrufer ist der letzte Meister, die Art kommt aus der Agententabelle. Der Spawn-Finder nimmt die Spawn-Datensätze der Minions der Arten (mit Meister) in der Reihenfolge ihres ersten Auftretens, Aufrufer ist der Meister. Die Finder für Zauber der Minions (`MinionCastCastFinder`) brauchen die Animationszauber und fehlen. Die Finder der Erweiterungen (Heilung, Barriere) hängen an Daten, die der Core nicht liest; ihre Skills gelten als unbekannt (ein Barriere-Finder erklärte bei Skill 43448 die Casts, die C# trotz Effektdaten findet).

Die 18 Abweichungen: 14 gehören zu vier Skills (62597, 24755, 10202 und -21), für die der Core keinen Effekt-Datensatz mit dem gesuchten GUID im Log findet, obwohl C# Casts hat; Ursache nicht gefunden. Der Rest sind Reihenfolge und Abklingzeit bei Ereignissen im selben Moment (Skill 9292 und 6154). Weaver sind ausgenommen: C# schreibt deren Attunement-Buffs in den Kampfdaten um (`TransformWeaverAttunements`), die Finder der Weaver-Liste und die der Attunement-Buffs 5575, 5580, 5585 und 5586 gelten dann als nicht portiert. Ein Fehler war lehrreich: Bei `SecondaryEffect`-Prüfern liegen der Haupt- und der zweite Effekt in verschiedenen Listen, aber an gleicher Position (gleichzeitig erzeugte Paare); der Ausschluss "nicht derselbe Effekt" darf nur in der eigenen Liste gelten.

Nicht portiert: die übrigen rund 230 Finder (inline geschriebene Prüfer, Dauer-Prüfer, Prüfer auf laufende Animationszauber; Minion-Zauber-, Marker-, Geschoss-, Heilungs- und Barriere-Finder; Waffentausch-Zeit; Ingenieur-Kits), die von Hand geschriebenen Cast-Berechnungen in `EICastParse` (Effekt-/Buff-Casts einzelner Spezialisierungen) und die Finder der Encounter-Logik. Die Animationszauber selbst (Aktivierungs-Datensätze) fehlen im Core, deshalb gibt es keine vollständige Rotation.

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
