# ChoiceScript (and Twine / Ink) features Ley may have overlooked

Audit date: 2026-12-19. Nothing else in the repo was changed.

## How this was done

- **Ley side.** Read `README.md`, `SPEC.md`, `GRAMMAR.md`, `STDLIB.md`, `AGENTS.md`, `PROTOTYPE-NOTES.md`. Read `BUILTINS` in `proto/ley_proto/interp.py` and `BUILTIN_NAMES` in `core/src/builtins.rs` (identical sets). Grepped `proto/`, `core/src/` and the docs for `restart`, `page_break`, `fake_choice`, `input_number`, `ifid`, `image`, `redirect`, `purchase`, `stat_chart`, `[stats]`, `undo`, `title`, `author`. Only `SPEC.md` mentions `[stats]` and `restart` (as a plan, "after version 1"). No code implements them. Ran one probe: a `stop` inside a hub option is an error, and code after a `hub` can never run (see gap 1).
- **ChoiceScript side.** Fetched the official pages: *Introduction to ChoiceScript*, *Advanced ChoiceScript*, *ChoiceScript* (the commands reference at `/make-your-own-games/choicescript/`), *Important Commands and Techniques*, *Customizing the Stats Screen*, *Achievements in ChoiceScript*, the Nov 2023 "HTML exports, checkpoints and achievements" post, the `*create_array` post, and the ChoiceScript Wiki `Stat_chart` page (its "More commands" index lists every wiki command). The wiki's `Category:Commands` URL itself was refused by the fetch tool's allowlist, and `raw.githubusercontent.com` (the `scene.js` source) is blocked by the network proxy, so the command list comes from the wiki index plus the official pages.
- **Not confirmed from a fetched page** (marked `[unverified]` below; listed from the task brief or memory): `*delay_break`, `*delay_ending`, `*goto_random_scene`, `*save_game`, `*restore_game`, `*scene_list` details, `*share_this_game`, `*restore_purchases`, `*purchase`, `*check_purchases`, the `choice_is_*` / `choice_purchased_*` family beyond the ones named in the docs I did fetch, and the exact `mygame.js` contents.

Status words: **Yes** = Ley has an equivalent. **Partial** = covers some of it. **NOTHING** = not in the spec or the code. **Design** = deliberately not in Ley. **Skip** = platform or business feature that does not belong in the language.

---

## 1. Coverage table

### 1.1 Variables and assignment

| ChoiceScript | Does | Ley | Where |
|---|---|---|---|
| `*create` | Persistent variable, only in `startup.txt` | Yes | Top-level `x = 1` in any file (SPEC 7.1; ref 05) |
| `*create_array`, `*temp_array`, `name[i]`, `name_count` | Numbered variables | Yes (better) | `list`, `map` (STDLIB 3, 6; ref 10, 12) |
| `*delete`, `*delete_array` | Remove a variable | Design | Names are fixed at compile time |
| `*temp` | Variable that lives in one scene | Yes | `let` (decision 69; ref 52) |
| `*set x v` | Assign | Yes | `x = v` (ref 05, 07) |
| `*set x +n`, `-n`, `*n`, `/n` | Relative change | Yes | `+= -= *= /=`, `gains`, `loses` (decision 47; ref 34) |
| `*set x %+ n` (fairmath add) | `x + (100-x)*n%` | **Partial** | No form for it. `x += 20%` is 20% of the *current* value, which is different. See gap 4 |
| `*set x %- n` (fairmath subtract) | `x - x*n%` | Yes | `x -= 20%` is exactly this (decision 39, STDLIB 10b) |
| `*set x "text"` | Text value | Yes | `name = "Maren"` |
| `*set {var} v`, `${{var}}`, `*goto {var}`, `*setref`, `*gotoref`, `*gosubref` | Name a variable or label through another variable | Design | Ley has maps and lists instead. The deprecated `*...ref` forms need no equivalent |
| `choice_*` built-in variables | Platform flags | Skip | See 1.9 |
| Variable types (number, string, boolean) | Dynamic | Yes (better) | `int`, `double`, `bool`, `text`, ranges (SPEC 7.1) |

### 1.2 Operators and functions

| ChoiceScript | Does | Ley | Where |
|---|---|---|---|
| `+ - * /` | Arithmetic | Yes | Ley has real precedence (CS needs brackets) |
| `^` | Power | Partial | `pow(x, y)` only (STDLIB 10). No operator, which is fine |
| `modulo` | Remainder | Yes | `%` is floor modulo (decision 63) |
| `&` | Join text | Yes | `+` joins text (decision 30) |
| `word#n` | nth character | Yes | `s[n]`. 0-based in Ley, 1-based in CS (note in the importer) |
| `round(x)` | Round | Yes | `round`, also `floor`, `ceil` |
| `length(s)` | Text length | Yes | `length` |
| `log(x)` (base 10) | Logarithm | **NOTHING** | `ln` exists only inside the random generator. See gap 17 |
| `timestamp` | Current time | Design | Wall clock breaks determinism (AGENTS rule 1) |
| `=`, `!=`, `<`, `>`, `<=`, `>=` | Compare | Yes | `==` for equals. No `"2" = 2` coercion (by design) |
| `and`, `or`, `not(...)` | Logic | Yes | No brackets needed |
| `%+`, `%-` | Fairmath | Partial | See above |
| `true`, `false` | Booleans | Yes | |

### 1.3 Control flow and structure

| ChoiceScript | Does | Ley | Where |
|---|---|---|---|
| `*if / *elseif / *else` | Branch | Yes | `if / else if / else` (ref 08) |
| `*label`, `*goto` | Jump in a scene | Design | No `goto` (SPEC 4). Loops are `repeat`, `while`, `for each` (ref 35) |
| `*gosub`, `*gosub_scene`, `*params`, `*return`, `param_count` | Subroutine with parameters | Yes | `call name(args)`, `return` (ref 01, 09). No variable-length parameters |
| `*goto_scene` | Leave for another file | Design | `continue` hands over to the director; `force next` for experts (SPEC 4.3) |
| `*goto_scene scene label` | Enter a scene mid-way | Design | A scene is the unit. Split it into scenes |
| `*goto_random_scene` `[unverified]` | Jump to a random scene | Partial | The director plus `tag`, `chance`, `priority` (ref 31, 39). Recipe, no new syntax |
| `*finish` | End the scene, go to the next in `*scene_list` | Yes | `continue`, `sequence` (ref 27) |
| `*finish "Button text"` | Custom label on the Next button | **NOTHING** | See `pause` (gap 6) |
| `*scene_list` | Order of scenes | Yes (better) | Director with `when`/`priority`, and `sequence` |
| `*ending` | "Play again" menu | Partial | `finish_game "Name"` ends and names the ending. No play-again or restart. See gap 2 |
| `*restart` | Reset the game | **NOTHING** | Gap 2 |
| `*looplimit N` | Raise the loop guard | Yes | `[limits] loop_rounds`, `hub_rounds`, `call_depth` (ref 61) |
| `*bug "msg"` | Crash with a message | Yes | `assert(false, "msg")` (STDLIB 13) |
| `*comment` | Author note | Yes | `#` (decision 39) |
| `*script` | Run JavaScript | Design | Violates determinism. A host-function hook could come later |
| `implicit_control_flow` | Fall-through flag | Design | Ley scenes that end with no hub or continue get F007 |

### 1.4 Choices

| ChoiceScript | Does | Ley | Where |
|---|---|---|---|
| `*choice` + `#option` (one-shot, branches then rejoin) | Fork the story | **NOTHING** | `hub` always loops. Nothing after a hub can run. **Top gap, see gap 1** |
| `*fake_choice` | Options that only change a line, then continue | **NOTHING** | Same gap (gap 1) |
| `*if (c) #opt` | Hide an option | Yes | `"text" if c` (ref 02) |
| `*selectable_if (c) #opt` | Show but grey out | Yes | `"text" needs c` (decision 64; ref 47) |
| `*hide_reuse #opt` | Hide after use | Yes | `once` |
| `*disable_reuse #opt` | Grey out after use | **Partial** | `once` hides. Only a flag plus `needs` greys it. Gap 12 |
| `*allow_reuse #opt` | Exempt from a file-wide "no reuse" | Yes | Default: options repeat. There is no file-wide switch, so nothing to exempt from. Gap 12 covers the switch |
| `*hide_reuse` / `*disable_reuse` at the top of a file | All options once-only | **NOTHING** | Gap 12 |
| Options generated from data | Not in CS | Yes (extra) | `for each` in a hub, `choose()` (decision 74) |
| Option hint text | Not in CS | Yes (extra) | `hint "..."` (decision 39) |

### 1.5 Player input and randomness

| ChoiceScript | Does | Ley | Where |
|---|---|---|---|
| `*input_text var` | Typed text | Yes | `ask("question")` (STDLIB 13a; ref 56). Re-asks on blank |
| `*input_text var allow_blank` | Accept empty | **NOTHING** | Gap 7 |
| `*input_number var min max` | Typed number in a range | **Partial** | `ask` gives text; `int(...)` fails the game on a bad number. No range, no retry. Gap 7 |
| `*rand var min max` | Random whole number | Yes | `rand(a, b)`, `random_int`, `roll` (STDLIB 11) |
| Pronoun / gender pick | Hand-coded with `*if` | Yes (extra) | `choose_pronouns` (ref 57) |

### 1.6 Text and presentation

| ChoiceScript | Does | Ley | Where |
|---|---|---|---|
| `${var}` | Insert a value | Yes | `{var}` |
| `$!{var}` | Capitalise the first letter | Yes | `{capitalize(var)}` |
| `$!!{var}` | Upper case | Yes | `{upper(var)}` |
| `@{n a|b|c}` multireplace | Pick text by number (true is the first option) | **Partial** | `{if c: a|b}` covers booleans. `{a|b|c}` is random, not by number. No "pick the nth". Gap 14 |
| `[b]...[/b]`, `[i]...[/i]` | Bold, italic | **NOTHING** | Text is plain. Gap 5 |
| `\"`, `\\` | Escapes | Yes | `\" \\ \n \{ \} \|` (GRAMMAR 2.5) |
| `*line_break` | Line break inside a paragraph | Yes | `\n` in a text line |
| `*page_break [text]` | "Next" button, new page | **NOTHING** | A one-option `hub` is a workaround. Gap 6 |
| `*image file [align] [alt]` | Show an image | **NOTHING** | Gap 13 |
| `*sound` `[unverified]` | Play audio | **NOTHING** | Skip for v1 (reason in gap list) |
| `*link url [text]` | Web link | **NOTHING** | Gap 15 |
| `*stat_chart` (`text`, `percent`, `opposed_pair`, custom labels, `${}` labels) | Draw stats | **NOTHING** | `[stats] show/hide` is in the SPEC only, not built, and has no chart types or labels. **Gap 3** |
| `choicescript_stats.txt` | Author-written stats scene | **NOTHING** | Gap 3 |
| "Show Stats" button | Player opens stats | **NOTHING** | Planned (SPEC 8.1, "after version 1") |
| `*redirect_scene` | Stats screen jumps into the game | **NOTHING** | Gap 3 (skip this part) |
| Stat bars shown as 0 to 100 | Display | Partial | Ley ranges (`int[0..100]`) give the bar its scale for free once a chart exists |

### 1.7 Saves, restart, checkpoints

| ChoiceScript | Does | Ley | Where |
|---|---|---|---|
| Automatic browser save per page | Resume where you left off | Partial | Spec says autosave each loop (SPEC 3). Saves are replay files; a web player is not built (SPEC 12, 8.1) |
| `*show_password` | Text code with the whole game state | Partial | The `.leysave` file is portable. No in-game command or player UI |
| `*save_game`, `*restore_game` `[unverified]` | In-game save and restore | Partial | CLI only: `save FILE` at a prompt, `--load` (SPEC 12). No in-story command |
| `*save_checkpoint [slot]`, `*restore_checkpoint [slot]`, `choice_saved_checkpoint[_slot]`, `choice_just_restored_checkpoint`, `checkpoint_exclusions` | Retry from a point | **NOTHING** | Easy to build on replay saves. Gap 9 |
| Saves survive a game update | New build, old save still loads (CS stores variables, not choices) | **NOTHING / risk** | A changed game refuses an old save (SPEC 12, decision 70). Snapshots and migrations are "later". **Gap 8** |
| Undo / Back | Not in CS | NOTHING | See Twine/Ink table |
| Restart keeps achievements only | Behaviour of `*restart` | NOTHING | Gap 2 |

### 1.8 Achievements, metadata, startup

| ChoiceScript | Does | Ley | Where |
|---|---|---|---|
| `*achievement name visible/hidden points "Title" "before" "after"` | Declare | Partial | `[achievements] name = "description"` only (STDLIB 13b; ref 50). No title, points, hidden flag, post-earned text. Gap 10 |
| `*achieve name` | Unlock | Yes | `achieve("name")` |
| `*check_achievements` + `choice_achieved_<name>` | Test earned ones, even from earlier plays | Partial | `achieved("name")` works within one playthrough only (unlocks "belong to one playthrough"). CS achievements persist across restarts and plays. Gap 10 |
| `*title`, `*author` | Metadata | **NOTHING** | `[project] name` only. Gap 11 |
| `*ifid` | Unique game id, needed for browser saves and HTML export | **NOTHING** | Gap 11 |
| `startup.txt` | `*create`, `*title`, `*scene_list`, `*achievement` | Yes | `ley.toml` plus `world/*.ley` (showcase `tideglass`) |
| `mygame.js` `[unverified]` | Per-game JavaScript options | Design | Settings live in `ley.toml` |
| `scenes/*.txt` UTF-8 | Files | Yes | `.ley`, UTF-8 |
| `randomtest`, `quicktest` | Automated testing | Yes (better) | `ley test`, `--every-option`, `--goal`, `ley words` (ref 44, 51). `quicktest` visits every option; `--every-option` does that |
| Export to one HTML file | Distribution | **NOTHING** | Gap 16 |
| Error report by email | Player sends crash | NOTHING | Skip (hosting question) |

### 1.9 Platform and business commands (all Skip)

`*purchase`, `*restore_purchases`, `*check_purchases`, `*check_registration`, `*more_games`, `*share_this_game`, `*page_break_advertisement`, `*finish_advertisement`, `*delay_break`, `*delay_ending` `[unverified]`, `choice_purchased_*`, `choice_is_advertising_supported`, `choice_is_web`, `choice_is_steam` and similar `choice_*` platform flags, `choice_randomtest`, `choice_quicktest`.

Reason: they exist for Choice of Games' store, ad and Steam publishing. Ley games belong entirely to their authors (SPEC goal 6), and a platform flag in the story would break "same seed, same game". The tester already answers `ask`, so a `choice_quicktest`-style "am I being tested" switch is not needed. If the owner later wants a share button or store links, that belongs in the player or in `ley.toml`, not in story code.

---

## 2. Twine, Harlowe, SugarCube and Ink: what a stat-driven author expects

| Feature | Seen in | Ley | Notes |
|---|---|---|---|
| One-shot fork that rejoins ("gather", `*choice` then flow on) | Ink weave, CS | **NOTHING** | Gap 1 |
| Stats / character sheet panel, status sidebar, `{player}` style panel | SugarCube StoryCaption, CS stats | **NOTHING** | Gap 3 |
| Inventory display | SugarCube, Ink LIST | Partial | `counter` and `set` hold the data; nothing shows it. Gap 3 covers a `show each` line |
| Save slots, save to file, load | SugarCube Saves dialog | Partial | Save file exists; no slot UI. Gap 8 |
| Undo / Back one choice | Harlowe `(undo:)`, SugarCube `<<back>>` | **NOTHING** | Free with replay saves (drop the last choice). Gap 9b |
| Restart | all | **NOTHING** | Gap 2 |
| Passage history, "visited before", "previous passage" | `visited()`, `previous()`, `(history:)` | Partial | `.times`, `.last`, `.since` (decision 49). No "scene before this one". Gap 18 |
| Links that carry variables (`[[go->$dest]]`) | Twine | Yes | Hub `for each` (decision 74) |
| Tags on passages | Twine | Yes | `tag`, `scenes("x")` (ref 39) |
| Random pick, shuffle, `(either:)` | Harlowe | Yes | `.pick()`, `.shuffle()`, `weighted_pick` |
| Data maps and arrays | Harlowe `(dm:)`, `(a:)` | Yes | `map`, `list` and nine more |
| Typed text prompt, number box, confirm | `(prompt:)`, `<<numberbox>>` | Partial | `ask`; `choose` for yes/no; no number box (gap 7) |
| Live text: `<<timed>>`, `<<linkreplace>>`, `(live:)`, click-to-reveal | SugarCube, Harlowe | Skip | Needs a real-time page. Breaks "same choices, same game". A hub option that prints text does the same job |
| Widgets / macros | SugarCube `<<widget>>` | Yes | `fn` and `call` |
| Include another passage | `<<include>>` | Yes | `call` |
| Themes, CSS, fonts, night mode | all | Skip (player) | The player layer (SPEC 8.1) |
| Audio and images | SugarCube, Harlowe | NOTHING | Gaps 13 and 20 |
| Knots / stitches | Ink | Yes | Scenes |
| Tunnels (`->t->`) | Ink | Yes | `call` and `return` |
| Threads (`<-`, merge options from several sources into one menu) | Ink | Partial | Hub `for each` builds options from data; no way to pull options from several scenes. Gap 19 |
| Diverts (`->`) | Ink | Design | No `goto` |
| LIST types (named states, `++`, `?` contains, ranges) | Ink | Partial | `enum` plus `set`. No "next state" step. Gap 17b |
| Once-only vs sticky choices | Ink `*` and `+` | Yes | `once` (Ink's default is once; Ley's is sticky) |
| Fallback choice (`* ->` when nothing else is left) | Ink | **NOTHING** | Ley raises "player is stuck". Gap 11b |
| Choice text different from the line echoed | Ink `*[Hi]`, `[a]b` | Partial | The option label is shown; whether it is echoed is a player matter. Not specified |
| Sequences: stopping `{a|b|c}`, once-only `{!a|b}`, cycle, shuffle | Ink | Partial | `cycle:`, `stick:` and random exist. No "in order, stop at the last" and no "once each, then nothing". Gap 14 |
| `TURNS_SINCE(knot)`, `CHOICE_COUNT()` | Ink | Partial | `.since` exists. No choice count |
| Constants (`CONST`) | Ink | NOTHING | Gap 17c (nice) |
| Speaker tags / line tags (`# tag`) | Ink | NOTHING | Lines have ids (decision 36); no author tags. Gap 20 |
| External functions (host hooks) | Ink | NOTHING | Later, with the embedding API |
| `<<goto>>`, `(go-to:)` | Twine | Design | No `goto` |

---

## 3. Prioritised gaps and proposed Ley syntax

Rules used: plain words, one meaning per spelling, deterministic, no duplicates of something Ley already does. Every new reserved word must also be checked against existing example names (AGENTS rule 2).

### MUST HAVE

**Gap 1. A one-shot choice that rejoins the story** (`*choice`, `*fake_choice`, Ink gather)

Why: this is the most common ChoiceScript pattern (fork, branch text, then "either way..."). Ley's only menu is `hub`, which repeats until an option returns or continues. Probed: nothing written after a hub can run, and `stop` is rejected in a hub option. Authors have to cut the scene in two and `call` the second half. A fake choice (flavour only) has the same problem.

```
scene the_gate
  when location == gate
  "The guard blocks the road."
  choice
    "Show the pass" if has_pass
      "He steps aside."
    "Offer a bribe" needs gold >= 5
      gold -= 5
      "He pockets the coins."
    "Say nothing"
      "He stares at you."
  "Either way, the road north is open."     # runs after any option
```

All hub option words work the same (`if`, `unless`, `needs`, `once`, `hint`, `takes`, `for each`). An option may still `return`, `continue` or `finish_game`. A `choice` whose options only print text is a fake choice, so one word covers both CS commands. Name: `choice` is the plain word; check that no example uses it as a variable. Keep `hub` for menus that come back.

**Gap 2. Restart and play again** (`*restart`, `*ending`)

```
finish_game "The Long Road"     # unchanged: ends, names the ending; the player offers "Play again"
restart_game                    # start over from the beginning, keep achievements
```

Say in SPEC 8.1 that every player must offer "Play again" after `finish_game` (that matches `*ending`), so `restart_game` is only for a story that wants its own "start over" option. A restart makes a new empty save, keeps achievements (decision 67 plus gap 10) and keeps the seed unless `restart_game new_seed` (deterministic: seed + counter).

**Gap 3. A stats screen the author can shape** (`*stat_chart`, `choicescript_stats.txt`, inventory and status panels)

SPEC 8.1 only lists values. CS authors expect bars, opposed pairs, labels, headings and conditions. Ley knows each value's declared range, so a bar needs no `0..100` assumption.

```
stats
  heading "You"
  show "Name" name
  show "Gold" gold
  bar  "Strength" strength                  # scaled by the declared range
  pair "Brutal" "Finesse" brutality         # opposed pair; one value, two labels
  if has_ship
    heading "Your ship"
    show "Hull" ship.hull
  heading "Pack"
  show each item, n in pack                 # a counter or list: "rope  x2"
```

Keep `[stats] show/hide` (decision 32) for the quick case; a `stats` block replaces it. Player opens it with a "Stats" button at any choice; reading it never advances time or the dice. Hidden values (`hide`) still win. Skip CS's `*redirect_scene` (a stats screen that changes the story).

**Gap 4. Fairmath add** (`%+`)

`%-` already exists as `x -= 20%`. The missing half moves a value a share of the way to its top, so a high stat is harder to raise.

```
trust gains 20% toward 100          # trust + (100 - trust) * 20%
trust loses 20% toward 0            # same as trust -= 20%, spelled the other way
courage gains 30% toward max        # `max` means the top of its declared range, int[0..100]
```

Round with the single rounding rule (decision 55). The importer maps `*set x %+ n` to `x gains n% toward 100`. `toward` is a context word after a percentage in a `gains`/`loses` line.

**Gap 5. Bold and italic in story text**

```
"You read the sign: {bold: NO ENTRY}. {italic: Not even for you.}"
```

Same family as `{if ...}` and `{cycle: ...}`. No markdown characters, so nothing in existing text changes meaning. Plain-text players print the words with no marks, so screen readers and the tester see clean text.

**Gap 6. A "Continue" pause** (`*page_break`, `*finish "Button text"`)

```
"The door opens."
pause
"Beyond it, a corridor."
pause "Step inside"
```

`pause` shows one button (default "Continue") and waits. It costs no time and does not touch the dice. The tester presses it. Replaces the one-option-hub workaround.

**Gap 7. Number and blank-allowed input** (`*input_number`, `*input_text allow_blank`)

```
age = ask_number("How old are you?", 16, 90)        # re-asks until a whole number in range
nick = ask("A nickname?", allow_blank=true)         # gives "" when left empty
```

Samples for the tester come from the `player` stream, in range. Answers are saved with the choices, same as `ask` (decision 73).

**Gap 8. Saves must survive a game update**

CS stores variable values, so a patched game still loads old saves. Ley stores the seed plus choices and refuses a save if any source line changed (decision 70). For a published, updated game every player loses their save on each patch. Move the planned snapshots (SPEC 12 "later") up to v1: store the variables, instances, streams and due-list, keyed by *name*, with these rules: a variable that is new gets its declared start value; a removed one is dropped with a warning; a renamed one needs `renamed from old_name` in the source (a declaration line, not a script). The replay form stays for bug reports and the tester.

**Gap 9b. Undo ("Back") in the player**

Replay saves make it a one-line player feature (drop the last choice and replay). Put it in the player spec: `Back` (undo the last choice), `Restart`, and named save slots with export to a `.leysave` file. Not language syntax. Needs a flag for stories that forbid it: `[project] allow_back = false`.

**Gap 11. Game metadata** (`*title`, `*author`, `*ifid`)

```
[project]
title  = "The Keeper of Tideglass"
author = "A. Writer"
id     = "5b1c2f0e-...."          # made once by `ley init`; browser saves and exports key off it
```

`name` stays as the folder-safe name.

### NICE TO HAVE

**Gap 9. Checkpoints, "try again"** (`*save_checkpoint`, `*restore_checkpoint`, `choice_just_restored_checkpoint`, `checkpoint_exclusions`)

```
checkpoint "before_duel"
...
rewind "before_duel" keeping deaths        # back to that moment; `deaths` stays as it is now
```

Built on the replay machinery (return to a choice count). Named, deterministic. `keeping` is the `checkpoint_exclusions` list. Not in v1 unless an author needs a death-and-retry loop; `once` and flags cover most cases.

**Gap 10. Richer achievements that persist across plays**

```
[achievements.first_light]
title  = "First Light"
points = 10
hidden = false
before = "Light the lamp on your first night."
after  = "You lit the lamp."
```

Keep the one-line form for the simple case. CS allows 100 achievements and 1000 points in total; adopt those limits only if Steam export is ever built. Make unlocks outlive a restart and a new playthrough (CS does), stored beside the saves, so `achieved(...)` can also unlock content for returning players, which `*check_achievements` is used for. The tester must keep treating each run as fresh (decision 67).

**Gap 11b. Fallback option and "none left" handling**

```
hub
  "Search the shelf" once
    ...
  else                                    # shown only when nothing above can be picked
    "There is nothing left to find."
    return
```

Today the game stops with "player is stuck". Also works in `choice`. At most one `else`; its body must leave the menu (checked).

**Gap 12. Greyed "used" options and a file-wide switch** (`*disable_reuse`, top-of-file `*hide_reuse`)

```
"Ask about the king" once greyed         # after use: still listed, locked
hub once each                            # every option in this hub is once-only
```

`greyed` is a word after `once`. `hub once each` saves repeating `once`. `once` on an option still wins if written.

**Gap 13. Images**

```
show image "map.png" right alt "A chart of the coast"
```

`left`, `right` or nothing (centred). `alt` is required, so no image is inaccessible (decision 36). Files live in the project folder. The terminal player prints the alt text.

**Gap 14. Number-picked text and in-order text** (`@{n a|b|c}`, Ink sequences)

```
"The rope is {option rank: frayed|sound|new}."     # rank 1, 2 or 3 (1 is the first)
"The bell rings {in order: once|twice|three times}."   # then stays on the last
"A gull passes. {once: A second gull follows.|A third.}"  # each in turn, then nothing
```

`option` errors if the number is outside 1..N (a missing-item error, decision 59). `{if c: a|b}` already covers true/false, so no second form for that.

**Gap 15. Web links**

```
"Read more at {link "the guide": "https://example.com/guide"}."
```

Only `https`. The player decides how to open it. Low priority.

**Gap 16. Export to one web page** (CS "Export to HTML")

`ley build web` writes a single `.html` file with the game, the web player and browser saves keyed by `id` (gap 11). Not language syntax, but without it Ley cannot be a full alternative to Twine's "Publish to file" or CS's export. Belongs to the WASM player work.

**Gap 17. Small maths and list steps**
- `log(x)` (base 10) and `ln(x)` as built-ins, to match CS and finish STDLIB 10. Must be bit-identical in both implementations (use the same series as the generator).
- 17b. `next(value)` / `previous(value)` on an enum, in declared order, for Ink-style states: `state = next(state)`; an error at the end.
- 17c. Optional `constant name = 5` at top level, assignments to it are errors. Low value.

**Gap 18. Which scene came before**

`previous_scene` (text name, or an error at the start, per decision 59). The existing `.last` and `.since` answer "when". Only add if authors ask; duplicates are a risk.

**Gap 19. Several scenes feeding one menu** (Ink threads)

`hub` takes `include other_scene_options`? Not recommended yet. Hub `for each` over data already covers the common case; revisit after authors write big town hubs.

**Gap 20. Line tags and speaker lines; sound**

`maren: "Hello."` as a speaker line, or `"..." tag voice` per line, for portraits and audio. Wait for the player design. Do not add `play sound` in v1: it needs a real-time player, and CS itself only supports ambient audio.

### SKIP (with the reason)

| Item | Reason |
|---|---|
| `*goto`, `*label`, `*goto_scene`, `*goto_scene ... label`, `*gotoref`, `*gosubref`, `*setref`, `*goto {var}`, `${{var}}` | Design rule: no `goto`, no variable names built from text. Lists, maps, `call` and the director cover every use. The importer rewrites them (decision 13) |
| `*goto_random_scene` | `tag` + `when` + `chance` + director does it, deterministically. A recipe in the docs is enough |
| `*script` and `mygame.js` | Run foreign code, breaks determinism and the tester. Host hooks later |
| `timestamp` | Wall clock; breaks "same seed, same game" |
| `choice_*` platform flags, `*purchase`, `*restore_purchases`, `*check_registration`, `*more_games`, `*share_this_game`, ad and `delay_*` commands | Choice of Games store features. Ley has no store, and games are the authors' own |
| `*delete`, `*delete_array` | Names are fixed at compile time (SPEC 7.1) |
| `^` operator | `pow()` exists; one way to do it |
| `"2" = 2` coercion | Ley compares like with like (GRAMMAR 7); the importer can add `int()` |
| `*redirect_scene` | A stats screen that changes the story muddles "reading stats costs nothing" |
| Live text (`<<timed>>`, `(live:)`) | Needs a real-time page; not reproducible |
| Themes, CSS | Player layer |
| Error reports by email | Hosting question, not language |

---

## 4. Top ten, in order

1. **No one-shot `choice` that rejoins** (gap 1). Biggest gap; hits nearly every CS story.
2. **No stats screen with bars, opposed pairs and labels** (gap 3). Only a plan to list values exists.
3. **Saves break on any game edit** (gap 8). Fatal for an updated, published game.
4. **No fairmath add** (`%+`) (gap 4). `%-` is already `-=` with a percentage.
5. **No restart / play again** (gap 2).
6. **No bold or italic** (gap 5).
7. **No pause / "Next" button** (gap 6).
8. **No `ask_number` with a range, and no blank-allowed `ask`** (gap 7).
9. **No title, author or id in `ley.toml`** (gap 11) and no Back/undo/save-slot spec for the player (gap 9b).
10. **Achievements lack title, points, hidden flag and survive-restart** (gap 10), and there is no `ley build web` export (gap 16).

Smaller: `else` fallback in a hub (11b), greyed once-options and `hub once each` (12), images (13), number-picked and in-order text (14), checkpoints (9), `log` (17).
