# Phase 4: Datenextraktor, Stand

Stand 2026-11-30, Branch `phase1-ingest`. Crates: `rust/ei-data`, `rust/ei-api`. Nichts in `rust/ei-data/src/generated` ist von Hand geschrieben.

| Nr. | Arbeitspaket | Stand |
| --- | --- | --- |
| 4.1 | IDs/GUIDs nach Rust-Konstanten | **erledigt**: `tools/gen/Gen-Ids.ps1` |
| 4.2 | Buffs | **erledigt**: C#-Dump per Reflection, `tools/gen/Gen-Buffs.ps1` |
| 4.3 | Mechaniken | **erledigt in Phase 7**: `docs/phase7/mechanics.tsv` mit `tools/gen/Gen-Mechanics.ps1`, die Bedingungen sind als Rust-Code portiert (`docs/phase7/MECHANICS.md`) |
| 4.4 | Schadensmodifikatoren, Instant-Cast-Finder | Tabellen erledigt (`tools/gen/Gen-Rules.ps1`); Auswertung der Modifikatoren für Buffs auf Spieler und Gegner portiert (im Vergleich ohne Abweichung), alle 663 Instant-Cast-Finder (im Vergleich ohne Abweichung), die Delegaten nicht, siehe unten |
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
| Spieler, alle Gegner | 5.736 | 0 |
| Spieler je Ziel | 16.343 | 0 |
| Boon-Graph der Spieler (`boonsStates`) | 950 | 0 |
| Zustands-Graph der Spieler (`conditionsStates`) | 950 | 0 |

Der erste Stand hatte 214 und 196 Abweichungen. Gefunden wurden drei Ursachen im Aufbau der Graphen, die an Treffern auf Segmentgrenzen und an der Binärsuche hängen:
- C# legt je Buff ein erstes Segment `(Logstart, Beginn des ersten Stapels, 0)` an, auch mit Länge 0; `FuseSegments` entfernt nur Segmente mit Beginn nach dem Ende. Mein erster Aufbau über Wertwechsel ließ diese Segmente weg und veränderte so die Suchpfade.
- Die Graphen "Anzahl Boons" und "Anzahl Zustände" werden mit `MergePresenceInto` in der Reihenfolge der Buffs gemischt, und der Zeitbereich des Ergebnisses hängt vom ersten Buff ab. Die Reihenfolge ist die des ersten Datensatzes des Buffs beim Agenten (`BuffResult::first_seq`), nicht die der ID.
- Ein leerer Graph (Gegner ohne Boons) ist nicht "voll".

Spezialisierung und Gruppe der Spieler kommen seit dem 2026-12-02 aus den Enter-Combat-Datensätzen (`LogLogic.UpdatePlayersSpecAndGroup`), und Spieler ohne Beteiligung am Kampf entfallen wie in C#; damit fielen die Abweichungen je Ziel von 7 auf 1 und die für alle Gegner von 45 auf 43. Der Vergleich der Spielerliste (`players`) und der `triggerID` zeigt 0 Abweichungen bei 103 Logs; nicht portiert sind die Zweige für Instanz- und WvW-Logs, Slothasor und unbekannte Begegnungen (der Korpus hat keinen Fall dazu).

Seit dem 2026-12-04 zeigen die Modifikatoren im Vergleich keine Abweichung mehr. Die letzten 43 (und die eine je Ziel) kamen daher, dass C# mehrere Agenten zu einem Gegner zusammenführt, der Core aber getrennte Buff-Verläufe hatte. Gefunden wurden sie mit einer vorübergehenden Ausgabe der gezählten Treffer in C# und Rust. `encounter::merged_agents` bildet nach:
- die neu gruppierten NPCs mit gleicher Instanz-ID (`RegroupSameAgentsAndDetermineTeams`), auch die, die keine Ziele sind, in der Reihenfolge ihres ersten Auftretens,
- den zweiten Xera mit den zusätzlichen Spawn- und Despawn-Datensätzen,
- Deimos unter 10 % Leben: der Körper-Gadget wird zu Deimos, von den Armen nur die Schadensdatensätze. Der ältere Weg ohne Angriffsziele ist nicht portiert,
- die gebundenen Eisbrut-Elementare bei Fraenir, die in C# früher enden als ihr letzter Datensatz.

Die zusammengeführte Sicht benutzen nur die Modifikatoren (Treffer und Buff-Verläufe); die übrigen Berechnungen arbeiten auf den unveränderten Datensätzen. Die letzten zwei Boon-Graphen (10 ms und 2 ms, beide Regeneration) stimmen seit dem 2026-12-16: C# sortiert Regenerations-Stapel nach der Heilkraft des ursprünglichen Gebers aus der Agententabelle, und `List.Sort` dreht bei genau drei Stapeln gleiche Werte um. Die Behandlung gleicher Zeitpunkte ist gesichert: Wählt man bei einem Treffer genau auf einer Segmentgrenze stets das frühere oder das spätere Segment, steigen die Abweichungen auf über 2.900.

**Instant-Cast-Finder (Stand 2026-12-01, `rust/ei-core/src/instant_casts.rs` mit `facts.rs`, `kits.rs` und `custom/`):** alle 663 Finder der Tabelle laufen im Core (ein Test, `every_finder_is_ported`, hält das fest).

Aufbau:
- `facts.rs`: ein Index der Datensätze des Logs, den die Finder und ihre Prüfer abfragen (`CombatData.HasGainedBuff`, `HasLostBuff`, `HasLostBuffStack`, `HasRelatedHit`, `IsCasting`, `HasRelatedEffect`, `HasSpawnedMinion`): Buff-Anwendungen und -Verluste, Treffer, Breakbar-Treffer, Animationszauber (Start- und Stopp-Datensätze je Agent und Skill gepaart wie `CreateCastEvents`), Geschosse, Effekte mit Endzeit (`DynamicEndTime`), Waffentausch, Positionen der Minions, Datensätze der Heilungs-Erweiterung.
- Arten: Buff-Gewinn, -Weitergabe und -Verlust, Schaden, Breakbar-Schaden, Effekt (auch nach Ziel und als Band-Together), Geschoss, Minion-Befehl, -Spawn und -Zauber, Heilung und Barriere der Erweiterung, Ingenieur-Kits (mit dem Zustand je Aufrufer und den Bündel-Skills aus `ei-api`).
- Prüfer: die, die Hilfsmethoden von C# erzeugen, sind `Check`-Werte der Tabelle (Spezialisierung von Quelle, Ziel und Umgebung, zweiter Effekt desselben Aufrufers, Dauer, kein laufender Zauber); der Dump benennt sie über den Namen der Methode des Lambdas. Die 77 inline geschriebenen Prüfer sind Regeln in `custom/`, eine Datei je Beruf wie die Helfer in C#.
- Waffentausch-Zeit (`GetTime`), Abklingzeit je Aufrufer in Datensatzreihenfolge, Zeitversatz, Minion-Meister.
- Weaver: `Facts::rewrite_weaver` ersetzt die Attunement-Datensätze der Weaver wie `TransformWeaverAttunements` (aus der Buff-Simulation des Weavers) und entfernt die Dual-Attunements der anderen Elementalisten (`RemoveDualBuffs`).

Messung (`ei-parity ... --damage`): Die Zauber der Länge 0 in `rotation` des C#-JSON (nur im Kampf) gegen die Casts des Cores, nur für Skills, bei denen jeder aktive Finder bekannt ist.

| Stand | portierte Finder | verglichen (Spieler x Skill) | Abweichungen |
| --- | ---: | ---: | ---: |
| nur Standardprüfer | 211 | 1.882 | 4 |
| benannte Prüfer, Minions, Effekt nach Ziel | rund 344 | 3.283 | 25 |
| Minion-Befehl und -Spawn | rund 430 | 3.384 | 18 |
| alle Arten, Kits, Erweiterung, Inline-Prüfer, Weaver | 663 | 6.295 | 40 |
| GUID-Tabelle nur mit Effekt-Inhalt | 663 | 6.295 | 12 |
| Animationsende ohne Start, manuelle Buff-Entfernungen | 663 | 6.292 | 7 |
| Schadensereignisse ohne Schaden und auf Verbündete, Effekt-Enden | 663 | 6.291 | 1 |
| Reihenfolge gespawnter Diener | 663 | 6.291 | 0 |

Die fehlenden Effekte (28 der 40 Abweichungen) hatten eine einfache Ursache: `ID_TO_GUID`-Datensätze tragen im Feld `overstack_value` die Art des Inhalts (`ContentLocal`: Effekt, Marker, Skill, ...), und Ids von Skills und Markern überschrieben die der Effekte. C# legt nur Effekt-Datensätze in die Tabelle.

Zwei weitere Ursachen waren: C# behält ein Animationsende ohne Start, wenn die Animation vor dem ersten Datensatz begann (sonst meldete der Core den verstärkten Skill von Band Together als Instant Cast), und manuelle Buff-Entfernungen (`BuffRemove.Manual`) sind in C# kein `BuffRemoveSingle` (sie verdeckten Casts von Relic of the Claw).

Die letzten Ursachen:
- Die Schadens-Finder sehen in C# auch Unterbrechungen, Todesstöße und Niederschläge (Schadensereignisse ohne Schaden) und Treffer, die als freundlich markiert sind (Skills 6154 und 9292).
- Effekt-Tracking-IDs werden im selben Millisekundenschritt wiederverwendet. Ein Endereignis gilt nur für Effekte, die im Log davor stehen, und die Effekte aus State Change 51, die Boden-Effekte und die Effekte an Agenten haben getrennte IDs (zweite Explosion der Minen, 6162 und -37).

Seit dem 2026-12-16 zeigen die Instant Casts keine Abweichung mehr (6.291 Vergleiche). Zuletzt lag Rise (30772) bei einem Reaper 2 ms anders: Von fünf gleichzeitig erscheinenden Dienern zählt der erste in der Reihenfolge der C#-Agentenliste, also stabil nach erstem Auftreten sortiert und bei Gleichstand in Tabellenreihenfolge.
- Die Barriere-Finder der Erweiterung kommen im Korpus nicht zum Einsatz (keine Barriere-Datensätze); ihre Logik ist nach dem C#-Code geschrieben und nicht geprüft.

Nicht geprüft werden kann, was der Korpus nicht enthält: Skills, die in keinem Log vorkommen, und die Finder der Erweiterung für Barriere.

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
