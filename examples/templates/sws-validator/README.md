# sws-validator

**The validator of ClearHMI.** This template is the living test project of ClearHMI, not an example for a customer. It has a
page for each function of ClearHMI, and each page says what to look at and when the result is correct. The project stays
aligned with the product:

1. A new visible function adds a sub-page to the validator.
2. The same function adds a section to this README, with the checks of that sub-page.
3. A change to a function updates its sub-page and its section.

Do not change this project to test something destructive. Generate a second project from the template, and do the
destructive test there (see step 8 of «Before you start»).

History: the template started on 01-12-2026 as `pipes-and-leaves`, the test template of phases B1-B4 and C1-C3 of the
plan [`docs/archive/2026-12-01-assistente-pipe-e-foglie.md`](../../../docs/archive/2026-12-01-assistente-pipe-e-foglie.md).
On 02-12-2026 the maintainer made it the validator of ClearHMI.

| | |
|---|---|
| **Resource** | none: internal variables, generators and a global script (`p5_pumps_sim`) move the values by themselves |
| **Use case** | the check of the functions of ClearHMI on the web viewer, on the LVGL panel and in the IDE |

## What is in it

- **Nine groups of pages** at the root of `page_tree`. Each group has a group page and its sub-pages (see «Groups and
  navigators»):
  - «Pipes» (`v_pipes`, the home page): `v_p1`, `v_p2`, `v_p3`, `v_p4` and `v_p7`.
  - «Tags» (`v_tags`): `v_p5` and `v_p10`.
  - «Energy» (`v_energy`): `v_p11`.
  - «Navigation and time» (`v_nav`): `v_p8`, `v_p9` and `v_p33`.
  - «Communication» (`v_comm`): `v_p12`, `v_p13` and `v_p38`.
  - «Phone» (`v_phone`): `v_p14` and `v_p39`.
  - «Charts» (`v_charts`): from `v_p15` to `v_p23`.
  - «Gauges» (`v_gauges`): from `v_p24` to `v_p30`.
  - «Pending checks» (`v_pending`): `v_p6`, `v_p34`, `v_p35`, `v_p36` and `v_p37`.
- **Forty-eight pages** in total: 9 group pages and 39 sub-pages. Each sub-page has captions that say what to look at
  and what is correct.
- **Languages**: `en` (the default) and `it`. The home page has a language selector (`v_pipes_lang`), and `v_p3` has
  one more (`o_p3_lang`).
- **Five faceplates**: `p1_strokes`, `p3_line`, `p4_line`, `p5_pump` and `p6_value`.
- **Six project symbols** (in `simboli:` of `project.yaml`) and **seven images** in `images/`: four symbols
  `prj:p6-*` and four images for `v_p6`, two symbols `prj:p34-*` and three images for `v_p34`.
- **Library symbols with nozzles** on `v_p2` and `v_p7`: tanks, valves, pumps, a filter, a tee. On `v_p7` each symbol
  keeps the size of its viewBox, so each nozzle is d 10.
- **Six global scripts**: `p5_pumps_sim` (`v_p5`), `p6_sim` (`v_p6`), `p9_time_sim` (`v_p9`),
  `p10_persistent_count` (`v_p10`), `p12_probe_sim` (`v_p12`) and `p38_sim` (`v_p38`).
- **Four sources**: `probe` (kind `http_probe`, `v_p12`) asks the panel itself, so it needs no plant. `ssh` (kind
  `ssh_exec`, `v_p13`) has port 1 and no password: it fails on purpose, and the page shows why. `absent` and
  `absent_always` (kind `modbus_tcp`, `v_p38`) ask 127.0.0.1 port 1, where no server listens: they never answer, and
  they have an expected absence.
- **One function**: `v_fn_bump` (`v_p6`, block G), for the 🧪 «Test functions» button.
- **Five alarms**: on `v_p14`, `p14_press_high` (Critical) and `p14_temp_high` (Warning); on `v_p37`, `p37_high`
  (Warning) and `p37_delayed` (Info), with the inhibit tag `p37.inhibit`; on `v_p38`, `p38_comm` (Warning), with the
  inhibit tag `absent.expected_absence`. The generators and the scripts of their tags change them in each period, so
  the alarms come and go by themselves.
- **Two wanted warnings** of the validator of the project: `p10.missing_get` and `p10.missing_index` read a tag that
  does not exist (`v_p10`).
- **Two types** with their instances: `p3_meter` (`p3_meter1`) and `p5_pump` (`p5_pump1`, `p5_pump2`, `p5_pump3`),
  with the nested type `p5_motor`.
- **Six commands above Viewer**: on `v_p5`, `p5_pump1.setpoint` (Admin), `p5_pump2.command` (Operator) and
  `p5_pump3.command` (Supervisor); on `v_p39`, `p39.pump` (Operator), `p39.oven` (Admin) and `p39.critical` (Operator,
  critical). Rule R7 of `check_templates.sh` does not apply to the validator.
- **No users.** A template has no `users.yaml` (rule R5 of `check_templates.sh`, since 18-12-2026): each project from
  it would have the same passwords. Step 3 of «Before you start» says which users to add.

The checks below come from the checklists of the sessions that made the pages. Each check gives where you do it, the
objects, the action, and when the result is correct. A check with **⚠ known defect** also tells what you see today.

Quoted labels of the IDE show the Italian text, then the English text. Quoted texts of the pages are in English, the
default language of the project.

## Before you start

1. Use an IDE and a runtime of `2.28.0-dev.23` or later. The pages `v_p7` to `v_p10` and the footer by levels need
   the functions of that dev: `nav_lines` and `nav_source: levels`, the time of the panel, the Bad of a computed tag
   with a missing input, the end piece of a branch on the side of the host pipe. The page `v_p11` (the object
   «Energy») needs `2.28.0-dev.31` or later.
2. In the IDE, create a project from the template «sws-validator».
3. Open Configurazione → Sicurezza → Utenti / Configuration → Security → Users, and add an Admin user. Save.
   Without users you see no lock: a project without users lets all users write.
   For the checks from outside the panel's network (`v_p39` and the «Security ▸» sections), add two Operator users
   too: `op_lan`, with «Accesso remoto» / «Remote access» off, and `op_remote`, with it on. Give them passwords that
   you use only for the test. Delete `op_remote`, or turn off its box, after the checks. `v_p37`, check 16 (shelving
   needs a Supervisor), uses `op_lan` too.
4. Deploy the project to the panel (TC620, PLX800 or other): Configurazione → Istanza → Device → Connessione →
   «Connetti» / Configuration → Instance → Device → Connection → «Connect», with the URL of the runtime.
5. On the panel, make sure that the LVGL viewer shows the home page «Pipes» (`v_pipes`).
6. Open the web viewer of the panel on port 7443, for example `https://<panel>:7443`.
   At the first access, accept the self-signed certificate.
7. For the anonymous web user, open the viewer in a private window, or log out. An anonymous user is Viewer.
8. Create a second project from the same template. Do there the checks that change the pages or write to the server
   (`v_p4`, checks 13, 15, 17, 18 and 19; `v_p5`, check 16; the IDE checks of `v_p6`; `v_p7`, check 10; `v_p8`,
   check 7; `v_p10`, check 5; `v_p38`, checks 6-9). The first project stays the same as the project on the panel.
9. For `v_p5`, use this order: first the trends and the locks, then the IDE, and last the import of the CSV.
   Do not change a tag before the checks on the viewer.
10. The lines of the trends of `v_p5` need approximately 2 minutes of history and a reload of the page.
    On the panel, go to a different page and come back.

## Groups and navigators

The root of `page_tree` has 9 group pages. Each group page has a short text and a navigator of its sub-pages
(`nav_source: children_of_current`). The frame `cornice` adds one navigator to each page, in the footer:
`navigatore`, with `nav_source: levels`, `nav_lines: 2` and `nav_lines_reversed: true` (since 04-12-2026). Line 1
has one button for each group, and line 2 has the pages of the group that is lit. `nav_lines_reversed` draws line 1
at the bottom: the groups are the bottom row, and the pages of the group are the row above them. Before, the frame had two navigators: `roots` in the footer and
`children_of_current` in the header. The header keeps the title and the clock.

The navigators are a check too. A new sub-page goes into `page_tree` as a child of its group. Then the group page and
the top row of the footer show it, with no other change.

| Group | Group page | Navigator of the group page | Sub-pages |
|---|---|---|---|
| «Pipes» | `v_pipes` (home page) | `v_pipes_pages` | `v_p1`, `v_p2`, `v_p3`, `v_p4`, `v_p7` |
| «Tags» | `v_tags` | `v_tags_pages` | `v_p5`, `v_p10` |
| «Energy» | `v_energy` | `v_energy_pages` | `v_p11` |
| «Navigation and time» | `v_nav` | `v_nav_pages` | `v_p8`, `v_p9`, `v_p33` |
| «Communication» | `v_comm` | `v_comm_pages` | `v_p12`, `v_p13`, `v_p38` |
| «Phone» | `v_phone` | `v_phone_pages` | `v_p14`, `v_p39` |
| «Charts» | `v_charts` | `v_charts_pages` | from `v_p15` to `v_p23` |
| «Gauges» | `v_gauges` | `v_gauges_pages` | `v_p24`, `v_p25` |
| «Pending checks» | `v_pending` | `v_pending_pages` | `v_p6`, `v_p34`, `v_p35`, `v_p36`, `v_p37` |

1. **web and LVGL** — `navigatore` (footer of the frame), the bottom row
   Look at the footer. Push each button of the bottom row.
   Correct if: the bottom row has 9 buttons, «Pipes», «Tags», «Energy», «Navigation and time», «Communication», «Phone», «Charts», «Gauges» and «Pending checks», in this order. Each
   button opens its group page. On a group page and on each of its sub-pages, the button of that group is blue
   (`#2563eb`). The group stays lit on its sub-pages (decision of the maintainer, 02-12-2026).
2. **web and LVGL** — `navigatore`, the top row
   Open each group page, then each of its sub-pages.
   Correct if: the top row has the sub-pages of the group that is lit, and only those. On a sub-page, the button of that
   sub-page is blue. Each row divides the width among its own buttons: 9 groups in the bottom row, 5 pages in the top
   row for «Pipes». The buttons of the groups do not move when the page changes.
3. **web and LVGL** — `v_pipes_pages`, `v_tags_pages`, `v_energy_pages`, `v_nav_pages`, `v_comm_pages`, `v_phone_pages`, `v_charts_pages`, `v_gauges_pages`, `v_pending_pages`
   Open each group page. Read its text and its navigator.
   Correct if: each group page shows a text (`v_pipes_text1`, `v_pipes_text2`, `v_tags_text1`, `v_energy_text1`, `v_nav_text1`, `v_comm_text1`,
   `v_phone_text1`, `v_charts_text1`, `v_gauges_text1`, `v_pending_text1`) and a button for each sub-page of its group. «Pipes» lists «Stroke width», «Points and
   segments», «Values on the pipe», «Branches» and «Connections and fittings». «Tags» lists «Leaves of an instance»
   and «Computed with a missing input». «Energy» lists «The object «Energy»». «Navigation and time» lists «Navigators», «Panel time» and «Area anchor». «Communication» lists «HTTP probe», «SSH command» and «Expected absence». «Phone» lists «Operator on a phone» and «Remote link». «Charts» lists «Trend», «Trend markers», «Bar chart», «Bar chart texts», «Bar chart scale and grid», «Bar chart angles», «Bar chart legend», «Bar chart colours and quality», «Trend grid» and «Trend series menu». «Gauges» lists «Gauge basics», «Gauge drawing», «Gauge styles», «Gauge styles, light page», «Gauge instrument», «Gauge ISA», «Gauge ISA, light page» and «Gauge presets». «Pending checks»
   lists «Symbols and quality», «Symbol blend», «Object style», «Object style, light page» and «Alarm inhibition». The title on the left of the header (`titolo`) is the name of the current page.
4. **web and LVGL** — `v_pipes_lang`, all the texts of the frame and of the group pages
   On the home page, switch the language en ↔ it.
   Correct if: the names of the groups and of the pages, in the two rows of the footer, change language. The texts
   of the group pages change language too. On LVGL each text has 4 lines or less.

## Pipes ▸ Stroke width (v_p1, phase B1)

The faceplate `p1_strokes` (160 × 130) shows in 7 instances. The ruler on the left (`r_*`) draws the same objects on
the page, with the same numbers. Each pipe, line and polyline must have the stroke width of the ruler.

1. **web** — `r_box`, `r_arrow`, `r_metal`, `r_flow`, `r_line`, `r_poly`, `fp_ref`
   Open the page «Stroke width». Compare the ruler on the left with `fp_ref` (no scale).
   Correct if: the two boxes are the same. Arrow 5 px, metal 12 px, flow 10 px, line 4 px, polyline 6 px. The metal
   pipe has a dark outline of 1 px on each side.
2. **web** — `fp_fit_small`, `r_*`
   Compare `fp_fit_small` (fit 0.6×, 96 × 78) with the ruler.
   Correct if: the content is shorter. Each pipe, line and polyline has the stroke width of the ruler, not 0.6 times.
3. **web** — `fp_fit_large`, `r_fit_large_frame`, `r_*`
   Compare `fp_fit_large` (fit in a box of 300 × 195: factor 1.5) with the ruler. Look at its frame
   `r_fit_large_frame`.
   Correct if: each stroke width is that of the ruler, not 1.5 times. The dark box of the definition (240 × 195) is
   in the centre of the lighter frame, with an empty band of 30 px on the left and on the right.
4. **web** — `fp_stretch`
   Compare `fp_stretch` (stretch 2× in width, 1× in height) with the ruler.
   Correct if: the lines are two times longer, with the same stroke width. The zig-zag of the polyline is wider, not
   thicker. The arrow has the size of the ruler.
5. **web** — `fp_zoom`
   Compare `fp_zoom` (`faceplate_zoom` 2) with the ruler.
   Correct if: positions and lengths are double. The stroke width of pipes, lines and polyline is not double.
6. **web** — `fp_fit_zoom`, `fp_fit_small`
   Compare `fp_fit_zoom` (fit 0.6× with `faceplate_zoom` 2) with `fp_fit_small`.
   Correct if: they are the same. The zoom has no effect when there is `faceplate_scale`.
7. **web** — `fp_legacy`
   Look at `fp_legacy` (`faceplate_scale: true`, the value of older projects).
   Correct if: it shows as stretch 0.5 × 1. The lines are half as long, with the same stroke width.
8. **web** — `r_arrow`, `r_metal`, the children `arrow` and `metal` of each `fp_*`
   Measure the blue arrow and the flanges of the metal pipe in each box, against the ruler.
   Correct if: the arrow (25 px) and the flanges have the size of the ruler in each box.
9. **web** — `r_metal`, the child `metal` of `fp_zoom` and of `fp_fit_small`
   Measure the dark outline of the metal pipe in `fp_zoom` and in `fp_fit_small`, against the ruler.
   Correct if: 1 px on each side in each box (body 12 + 2 = 14 px).
10. **web** — `r_flow`, the child `flow` of each `fp_*`, `v_flow`
    Look at the pipe with the flow in the ruler and in the 7 instances. Read `v_flow`.
    Correct if: the flow moves in all the 8 pipes and turns back every 4 s, all at the same time (`v_flow` shows
    -1 / 1). On the web the dashes move in small steps, about 12 a second, and all the pipes step together. The light stripe is 3.5 px, the dashes are 6/14 px, and the speed is that of the ruler in each box.
11. **LVGL** — `r_*`, `r_fit_large_frame`, `fp_ref`, `fp_fit_small`, `fp_fit_large`, `fp_stretch`, `fp_zoom`,
    `fp_fit_zoom`, `fp_legacy`
    Do the same comparisons on the panel: ruler, `fp_ref`, `fp_fit_small`, `fp_fit_large` (with the bands of 30 px),
    `fp_stretch`, `fp_zoom`, `fp_fit_zoom`, `fp_legacy`.
    Correct if: each stroke width is that of the ruler, in each box. Arrow, flanges and the outline of 1 px have the
    same size everywhere. `fp_fit_large` is in the centre, with bands of 30 px. The flow turns back every 4 s, with
    dashes of 6/14 px in all the boxes.
12. **web and LVGL** — `fp_fit_small`, `fp_fit_large`, `fp_zoom`
    Put the web page and the panel side by side. Compare `fp_fit_small`, `fp_fit_large` and `fp_zoom`.
    Correct if: the image is the same, also the bands of 30 px of `fp_fit_large`: arrow, outline of the metal pipe,
    dashes and speed of the flow too (defects 1-3, fixed on 02-12-2026).
13. **IDE** (properties panel) — `r_flow`, `r_arrow`, `r_metal`
    Open the page in the editor of the IDE. Select `r_flow` (a pipe of the ruler).
    Correct if: «Spessore (px)» / «Thickness (px)» is in the section «Stile» / «Style», next to «Tratteggio (es.
    6,3)» / «Dash (e.g. 6,3)». The section «Colori» / «Colours» has no field for the stroke width.
14. **IDE** (canvas) — `fp_*`
    In edit mode, look at the 7 instances (WYSIWYG). Then turn on the effects preview («Effetti» / «Effects» in the
    toolbar).
    Correct if: stroke widths and centring are the same as at run time. With the effects preview on, the flow moves.

## Pipes ▸ Points and segments (v_p2, phase B2)

You change the paths only in the IDE. At run time the page must be the same on the web and on the panel.

1. **IDE** (canvas) — all the pipes, the polyline and `o_motion`
   After each operation of the checks below («+», a dragged segment, «Togli il punto» / «Remove the point»), push
   Ctrl+Z one time.
   Correct if: one Undo goes back to exactly the step before. There is no step for each pixel, no double step, and no
   step that changes nothing.
2. **IDE** (canvas) — `o_straight`
   Select the straight pipe with 4 points. Click the «+» at the middle of a segment. Drag a segment diagonally.
   Right-click an internal point → «Togli il punto» / «Remove the point».
   Correct if: the «+» adds a handle at the middle of the segment. The segment moves in all directions with its two
   points. The menu shows only on the internal points, and it removes the point.
3. **IDE** (canvas) — `o_ortho`
   Select the free orthogonal pipe (3 written points). Count the yellow handles. Drag diagonally the vertical
   segment on the left, then the horizontal segment at the bottom.
   Correct if: there are 5 handles, on the corners that you see (also on the two elbows that are not written). The
   vertical segment moves only to the right and to the left, the horizontal segment only up and down: they stay
   vertical and horizontal.
4. **IDE** (canvas and list of the waypoints) — `o_ortho`
   Click the «+» at the middle of the horizontal segment at the top. Touch a yellow handle. Push Ctrl+Z.
   Correct if: a new handle shows at the middle of the segment, with two «+» in place of one. The waypoints go from 5
   to 6. A touch on a different handle does not remove it.
5. **IDE** (canvas) — `o_ortho`
   Right-click the elbow at the top left (480,175) → «Togli il punto» / «Remove the point». Push Ctrl+Z. Then
   right-click the point at the bottom (480,290) → «Togli il punto» / «Remove the point».
   Correct if: each of the two removals makes the pipe a straight line at y 175, with no turn back. Before
   2.28.0-dev.28 the elbow at the top did not change the drawing (the router put the corner back): now, when the
   router would put the same corner back, the corner next to it goes too.
6. **IDE** (canvas) — `o_diag`
   Select the diagonal pipe (3 written points). Drag the horizontal segment at the top in any direction. Click the
   «+» at the middle of a segment. Right-click the written point (820,180) → «Togli il punto» / «Remove the point».
   Correct if: there are 5 handles, also on the elbows at 45°. The segment moves in all directions, and the router
   puts it back at 0°, 45° or 90°. The «+» gives a new handle. A removed written point makes the flat segment
   shorter. A removed router elbow changes the drawing too (from 2.28.0-dev.28): the elbow at (780,180) gives
   670,290 → 710,250 → 925,250.
7. **IDE** (canvas) — `o_bezier`
   Select the bezier with 4 points. Drag a segment on the straight line between two handles, where the «+» is.
   Click the «+». Right-click an internal point → «Togli il punto» / «Remove the point».
   Correct if: the grab lines and the «+» are on the chords between the written points, not on the curve. The
   operations change the written points, and the curve draws again through them.
8. **IDE** (canvas) — `o_dritto`
   The pipe is orthogonal, with the «dritto» oblique segment (point 3, `dritto: true`). Drag the first horizontal
   segment up and down. Then click the «+» at the middle of the oblique segment.
   Correct if: the drag moves the horizontal segment, and the oblique segment stays a straight line, with no elbow.
   After the «+», the oblique segment stays a straight line with a point at the middle.
9. **IDE** (canvas) — `o_two`
   The pipe is straight, with only 2 points. Right-click each of the two ends. Click the «+» at the centre. Push
   Ctrl+Z.
   Correct if: the ends have no menu «Togli il punto» / «Remove the point» (a pipe keeps a minimum of 2 points). The
   «+» adds the third point, and the Undo removes it.
10. **IDE** (canvas) — `o_poly`
    The polyline is closed (a triangle of 3 points). Click the «+» on the bottom side (the closing side). Push
    Ctrl+Z. Drag the bottom side. Push Ctrl+Z. Right-click a point → «Togli il punto» / «Remove the point». Then
    right-click the 2 points that stay.
    Correct if: there are light blue handles and 3 «+», one also on the closing side. The «+» on that side adds a
    point at the end of the list, at the middle of the bottom side. The drag of the bottom side moves the last and
    the first point together. With 2 points, the right-click does not give «Togli il punto» / «Remove the point».
11. **IDE** (canvas) — `o_motion`
    Select the orange dot (motion on a path, 3 points; «Mostra tracciato sul canvas» / «Show track on canvas» is on,
    the default). Click the «+» on a segment. Drag a segment. Right-click any point, also an end → «Togli il punto» /
    «Remove the point».
    Correct if: the orange handles are on the path, with the same operations as the pipe. The menu removes any point:
    the motion path has no minimum.
12. **IDE** (canvas) — `o_tank_valve`, `o_tank`, `o_valve`
    The pipe tank→valve is joined to the two ports and has 2 written elbows. Drag the vertical segment diagonally.
    Push Ctrl+Z. Right-click the elbow at the top (200,670) → «Togli il punto» / «Remove the point».
    Correct if: the vertical segment moves only to the right and to the left, and stays vertical. The ends stay on
    the port `n-right` of the tank and on the port `n-left` of the valve. «Togli il punto» / «Remove the point» on
    the elbow at the top moves the step near the valve, with no teeth. The elbow at the bottom gives the same drawing
    (from 2.28.0-dev.28; before, the router put the corner back and nothing changed).
13. **IDE** (canvas and list of the waypoints) — `o_valve_pump`, `o_valve`, `o_pump`
    The pipe valve→pump has no `points` in the file. Select it and count the handles. Click the vertical segment near
    the pump. Drag it to the left, then to the right. Look at the list of the waypoints.
    Correct if: there are 3 handles, on the two ends and on the corner at the top (504,670). The corner 16 px before
    the pump has no handle: it is the exit segment. The grab line is the vertical segment, from (504,670) to
    (504,700). To the left, the segment moves and stays vertical, with no oblique segments. To the right, it stops at
    x 504: past it, the pipe would go back on the exit segment. At the first touch, the list of the waypoints fills.
14. **IDE** (canvas) — `o_pump_out`, `o_pump`
    The pipe has one end on the port `n-top` of the pump and one free end. Drag the horizontal segment up, then down
    to the pump. Then drag the vertical segment above the pump to the left.
    Correct if: the free end follows the segment. The end on the pump stays on the port. Up, the vertical segment above
    the pump becomes longer. Down, the segment stops at y 634, the end of the exit segment: no U turn on the port. The
    vertical segment above the pump does not move: it is the exit of the port.
15. **IDE** (canvas) — `o_side`, `o_valve2`
    The pipe is straight (`routing: straight`), and it starts on the port `n-left` of the valve on the right. Drag the
    first segment (from the valve to the elbow) in different directions. Then drag the second segment.
    Correct if: with the first segment, only the elbow moves, and the segment turns around the joined end, which
    stays on the port. With the second segment, the elbow and the free end move together.
16. **web** — all the page `v_p2`
    Open the page «Points and segments» in the browser.
    Correct if: there are 8 boxes and a band at the bottom with 3 checks, each caption complete. The pipes are not
    cut. The metal pipes are joined to the ports. The closed triangle has a dark blue fill. The level of the tank goes
    up and down (`p2.level`, 60 s). The dot moves on its path (`p2.motion`, 20 s).
17. **LVGL** — all the page `v_p2`
    Open the same page on the panel, in en and in it (switch en ↔ it). Compare it with the web.
    Correct if: it is the same as the web. The captions are complete (4 lines or less, none cut). Orthogonal and
    diagonal paths, elbows, the straight oblique pipe, the closed triangle, the moving dot and the level of the tank
    are the same. The only expected difference: `o_bezier` does not draw. It is a known limit, and the caption says
    it. In the IDE, the badge △ has the warning «il progetto è per LVGL e il tubo `o_bezier` è `bezier`».

Note (04-12-2026): `o_tank` is 72 × 144, 0.9 of its viewBox, so its nozzle `n-right` is d 9. With `auto`, the
10 px pipe `o_tank_valve` gets a flange on the tank and on the valve. Up to that day the tank was 64 × 128 (nozzle
d 8), and `auto` put a reducer on the tank: the size of the nozzle and of the pipe differed by more than 15 %.
18. **IDE** (canvas) — `o_ortho`, then `o_tank_valve` (from 2.28.0-dev.28)
    Right-click the end at the right of `o_ortho` (610,175) → «Togli il punto» / «Remove the point». Push Ctrl+Z.
    Right-click the end on the tank of `o_tank_valve` → «Togli il punto» / «Remove the point».
    Correct if: the ends of a pipe with more than 2 points have the menu. On `o_ortho` the pipe ends at (610,290), the
    point before. On `o_tank_valve` the pipe starts at (200,707) and is no longer on the port of the tank.
19. **IDE** (canvas) — `o_ortho`, then `o_poly` (from 2.28.0-dev.28)
    Click the vertical segment at (480, 230) of `o_ortho`: it becomes blue. Push Delete. Push Ctrl+Z. Click a yellow
    handle in the middle of the pipe: it becomes yellow. Push Delete. On `o_poly` click a side, then push Delete.
    Correct if: Delete on a segment joins its two points into one, halfway, and the pipe stays one pipe; the ends stay
    where they are. Delete on a chosen handle removes it, as «Togli il punto» / «Remove the point». On the polyline the
    two points of the side become one at the middle of the side. Delete never removes the whole object while a point or
    a segment is chosen.

## Pipes ▸ Values on the pipe (v_p3, phase B3)

Web and LVGL must show the same text at the same place. At the top right there are the values with 3 decimals, for
the comparison.

1. **web and LVGL** — `o_p3_fromtag`, `r_p3_flow`, `r_p3_pressure`, `r_p3_temp`
   Compare the 3 labels with the values with 3 decimals at the top right.
   Correct if: without a format, the flow has 1 decimal and l/min, at 15 %. The pressure has 2 decimals and bar, at
   the middle and 10 px above (the defaults). The temperature has 0 decimals and °C, at 85 %. Web and LVGL show the
   same text at the same place.
2. **web and LVGL** — `o_p3_format`, `o_p3_lang`
   Read the 3 labels. Switch the language en ↔ it with the selector at the top (`o_p3_lang`).
   Correct if: «Supply» / «Mandata» is a fixed text. The middle label shows 3 decimals, because the written format
   wins over the tag. The label on the right, «pressure x.x bar» / «pressione x.x bar», changes with the language.
   The captions change with the language too.
3. **web and LVGL** — `o_p3_styles`
   Examine the colour, the size and the side of each label.
   Correct if: the temperature is light blue, 13 px (the defaults of the pipe). The flow is amber, 18 px, 20 px above.
   The pressure is red, 15 px, below the pipe (offset −26). «end» / «fine» is lime green, 10 px, on the right end
   (position 1).
4. **web and LVGL** — `o_p3_ortho`
   Look at the orthogonal pipe.
   Correct if: «start» / «inizio» is on the first end (position 0). The flow is on the right of the vertical segment.
   The pressure (offset −12) starts 12 px on the left of the vertical segment and goes across it. The temperature is
   on the last end. The two engines show the same.
5. **web and LVGL** — `o_p3_diag`, `o_p3_steep_dn`, `o_p3_steep_up`
   Look at the diagonal pipe and at the 2 short pipes at 60° below it.
   Correct if: on the segment at 45°, the label of the flow is above, moved 20 px up and to the right (when the two
   are equal, «above» wins). On the «\» segment, the text of the temperature starts on the right of the pipe. On the
   «/» segment, the text of the pressure starts on the left and goes across the pipe. The two engines show the same.
   Decide if the «/» case is correct: it is question 1 at the end.
6. **web and LVGL** — `o_p3_rtl`, `o_p3_up`
   Look at the pipe drawn from right to left and at the pipe drawn from the bottom to the top.
   Correct if: from right to left, the labels are above, «start» is on the right, the flow is at 25 % from the right,
   and «end» (position 1.4, out of range) stays on the left end. From the bottom to the top, the labels are on the
   right, «start» is at the bottom, and the temperature is at 25 % from the bottom.
7. **web and IDE** (LVGL: nothing) — `o_p3_bezier`, `c_p3_b4`
   Look at the bezier pipe. In the IDE, select it and drag its 2 light blue handles of the labels (not the 4 yellow
   handles of the points).
   Correct if: on the web and in the IDE, the flow (at 0.4) and the amber label of the temperature (at 0.9) are on the
   straight lines between the written points, not on the curve. During the drag, each label follows those lines, and
   `position` and `offset` change. LVGL does not draw the bezier: it is a known limit, as on `v_p2`. In the IDE, the
   badge △ has the warning «il progetto è per LVGL e il tubo `o_p3_bezier` è `bezier`».
8. **web and LVGL** — `o_p3_enum`
   Wait 4 s for each change of value.
   Correct if: without a format, the label shows STOP for 0 and the number 2 for 2 (the 2 has no name). The amber
   label shows [STOP] and [2]. The two engines show the same.
9. **web, LVGL and IDE** — `o_p3_legacy`
   Look at the pipe that has only the older `label`. In the IDE, select it and push «+ Aggiungi un'etichetta» /
   «+ Add a label». Then remove the new label with ✕.
   Correct if: on the two engines, «single label» is at the middle, 10 px above. In the IDE, «Etichette sul tubo» /
   «Labels on the pipe» is empty and there is no light blue handle. After the «+», the older label goes away and a new
   empty label shows (only the handle). After the ✕, the older label comes back. The older text stays in the YAML,
   and the IDE cannot change it: it is question 2 at the end.
10. **web and LVGL** — `o_p3_leaf`, `o_p3_slider`
    Move the slider as Viewer or without a login.
    Correct if: the label shows `p3_meter1.power` with 2 decimals and kW, from the member of the type. Before the
    first write, it can show «no value». The system accepts the write of a Viewer.
11. **web** — `o_p3_fp_native`, `o_p3_fp_fit`, `o_p3_fp_stretch`, `o_p3_fp_zoom` (faceplate `p3_line`)
    Compare the 4 copies of the same faceplate.
    Correct if: the values move in all the 4 copies. The copy with the zoom reads `p3.flow2`, and only the label of
    this faceplate reads it. In the fit 1.5×, texts, sizes and distances from the pipe increase 1.5×: the flow is
    18 px at 15 px from the pipe, the amber label 21 px at −30. In the zoom 0.75, they all decrease to 0.75×: the
    flow is 9 px at 7.5 px, the amber label 10.5 px at −15. In the stretch 1.5 × 1.25, the labels follow the smaller
    factor, 1.25×: the flow is 15 px at 12.5 px, the amber label 17.5 px at −25. The flow has 1 decimal and l/min.
    Until 02-12-2026 the stretch changed only the text of the flow (decision of the session, defect 13 below).
12. **LVGL** — `o_p3_fp_native`, `o_p3_fp_fit`, `o_p3_fp_stretch`, `o_p3_fp_zoom`
    Compare the same 4 copies on the panel.
    Correct if: the 4 copies are the same as on the web: sizes and distances of check 11, and the flow with 1
    decimal and l/min.
13. **IDE** (canvas) — `o_p3_styles`, `o_p3_ortho`, `o_p3_diag`
    Select a pipe. Drag the light blue handle of a label along the pipe and to the side. Push Undo.
    Correct if: the label follows the handle. `position` changes along the pipe, and `offset` changes to the side,
    also on a vertical segment and after the corners. One Undo goes back one step.
14. **IDE** (properties panel, «Etichette sul tubo» / «Labels on the pipe») — `o_p3_styles`, `o_p3_format`
    Change the text, the tag, the format, the position, the offset, the size and the colour of a label. Push «+
    Aggiungi un'etichetta» / «+ Add a label» on `o_p3_styles`. Remove a label with ✕.
    Correct if: each field changes only that label, and the canvas updates immediately. The «+» adds an empty label
    at the position of the last label + 0.25, or at half of that position if the last label is after 0.75, 10 px
    above. On `o_p3_styles` the position is 0.5. With an empty format field, the hint «dal tag» / «from tag» shows.

## Pipes ▸ Branches (v_p4, phase B4, points 1-5)

A branch is a pipe with an end on a different pipe: `from_obj_id` (or `to_obj_id`) is that pipe, and the port is
`at:<t>`, the fraction of its length. Zone A has a straight pipe with 7 branches. Zone B has an orthogonal pipe.
Zone C has the pipes that move and the chain of the depth. Zone D has the faceplates.

1. **web and LVGL** — `p4_main_a`, `p4_br_a10`, `p4_br_a25`, `p4_br_a40`, `p4_br_a50`, `p4_br_a60`, `p4_br_a75`,
   `p4_br_a90`
   Look at zone A. From the left: flat, metal, pvc, cable, metal with `start_marker: none`, signal, metal.
   Correct if: each branch starts on the pipe at its percentage and goes out at 90°. At the joint there is a flange
   on a25 and a90, and a union on a40 (pvc). The piece is on the branch, immediately out of the main pipe, not on its
   axis (fix of 03-12-2026, found on the WP630 with 2.28.0-dev.22). There is nothing on a10 (flat), a50 (cable),
   a60 (`start_marker: none`) and a75 (signal). Web and LVGL are the same.
2. **web and LVGL** — `p4_br_a90`, `p4_br_a10`, `p4_main_a`
   Compare `p4_br_a90` (metal, without `stroke_width`) and `p4_br_a10` (flat, without `stroke_width`) with
   `p4_main_a` (16 px).
   Correct if: `p4_br_a90` is as thick as the main pipe, 16 px. `p4_br_a10` stays at 8 px: the rule of the diameter
   applies only to the 2.5D styles. The two engines are the same.
3. **web and LVGL** — `p4_main_b`, `p4_br_b25`, `p4_br_b50`, `p4_br_b75`
   Look at zone B: the branches at 25 %, at 50 % (vertical segment) and at 75 %.
   Correct if: `p4_br_b50` goes out on the left of the vertical segment. The other branches go out perpendicular to
   the horizontal segments.
4. **web and LVGL** — `p4_main_b`, `p4_br_b50`, `p4_br_b25`, `p4_br_b75`
   Look at the dashes that move.
   Correct if: there is flow on `p4_main_b` and on `p4_br_b50`, which has its own flow. There is no flow on b25 and
   b75.
5. **web and LVGL** — `p4_br_b90`
   Look at the pipe that goes down on the right and ends on `p4_main_b` at 90 %.
   Correct if: it comes perpendicular from above and touches the main pipe, with a flange out of the body of the
   main pipe.
6. **web and LVGL** — `p4_mover`, `p4_main_c`, `p4_br_c1`, `p4_br_c2`, `p4_br_c3` (tag `p4.lift`)
   Look at zone C on the left for 20 s. The block moves 70 px (binding on y).
   Correct if: `p4_main_c` follows the block. c1 stays on the pipe, c2 on c1 and c3 on c2, on the two engines.
7. **web and LVGL** — `p4_ball`, `p4_main_m`, `p4_br_m1` (tag `p4.slide`)
   Look at zone C on the right for 16 s. The ball moves on its `motion_path` (`motion_tag`).
   Correct if: `p4_main_m` follows the ball, and `p4_br_m1` stays on `p4_main_m`, on the two engines. Do the check
   also with the page opened when `p4.slide` is already at 100.
8. **web and LVGL** — `p4_star_base`, from `p4_br_s1` to `p4_br_s9`
   Look at the fan of 9 branches below zone C.
   Correct if: the 8 blue branches start at one point, at 15 % of the base pipe. The amber branch (s9) starts at the
   centre of the base pipe: after 8 levels, its chain is not followed. The two engines are the same.
9. **web and LVGL** — `p4_fp_fit`, `p4_br_fit`
   Look at the instance in fit (0.75×) and at its branch on `p4_fp_fit/pipe`, `at:0.75`.
   Correct if: the branch starts on the last segment of the pipe, where you see it, and goes out at the bottom with a
   flange.
10. **web and LVGL** — `p4_fp_stretch`, `p4_br_stretch`
    Look at the instance in stretch (1.5× in width) and at its branch at `at:0.55`.
    Correct if: the branch starts on the vertical segment and goes out on the right (cable, with no joint piece).
11. **web and LVGL** — `p4_fp_zoom`, `p4_br_zoom`
    Look at the instance with zoom 1.25 and at its branch at `at:0.85`, without `stroke_width`.
    Correct if: the branch touches the last segment, with a flange. It is as thick as the pipe of the faceplate as it
    is drawn: 10 px, not 12.5. The pipe keeps its stroke width in true px also with the zoom (phase B1).
12. **web and LVGL** — `p4_fp_plain`, `p4_br_plain`
    Look at the instance with no scale and at the pipe that goes down on it.
    Correct if: `p4_br_plain` ENDS on `p4_fp_plain/pipe` at 25 %, on the first segment (`to_obj_id`). It comes
    perpendicular from above, with a flange.
13. **IDE** (canvas, on the second project) — `p4_br_a10`, `p4_main_a`, `p4_fp_fit/pipe`
    Drag the free end of a branch to the middle of a segment of `p4_main_a`. Then drag it on the pipe of `p4_fp_fit`,
    away from the centre and from the sides of the instance.
    Correct if: the magnet joins the end to the pipe of the page and to the pipe of the faceplate. Near the centre or
    a side of the instance, the point of the box wins (radius 12 px against 8 px). This is not a defect.
14. **IDE** (properties panel) — `p4_br_fit`, `p4_br_a50`
    Select `p4_br_fit`, then `p4_br_a50`.
    Correct if: the panel shows the target pipe (`p4_fp_fit/pipe`, `p4_main_a`) and «lungo il tubo, al 75 %» /
    «along the pipe, at 75 %», then «al 50 %» / «at 50 %».
15. **IDE** (canvas, on the second project) — `p4_fp_fit`, `p4_br_fit`, `p4_main_b`, from `p4_br_b25` to `p4_br_b90`
    Move and resize `p4_fp_fit`. Add a point to `p4_main_b`, or drag one of its segments (the handles of B2).
    Correct if: `p4_br_fit` stays on the pipe of the faceplate at 75 %. The branches of `p4_main_b` stay joined at
    their percentages.
16. **IDE** (canvas) — `p4_main_a`, `p4_br_a50`
    Drag the start of `p4_main_a` on `p4_br_a50`, away from the other pipes.
    Correct if: the magnet does not join it, because `p4_br_a50` depends on `p4_main_a`.
17. **IDE** (file of the page of the second project, then validation in the IDE) — `p4_main_a`, `p4_br_a50`
    In the file of the page, write `from_obj_id: p4_br_a50` and `from_port: at:0.5` on `p4_main_a`. Open the project.
    Correct if: there is an error on the two pipes: «il tubo è agganciato a un tubo che, attraverso i suoi capi, è
    agganciato a lui» (the pipe is joined to a pipe that, through its ends, is joined to it).
18. **IDE** (file of the page of the second project, then validation in the IDE) — `p4_br_fit`
    Write `from_obj_id: p4_fp_fit/xyz` on `p4_br_fit`. Then write `p4_fp_fit/label` and keep `at:0.75`.
    Correct if: with `xyz` there is the error «il faceplate `p4_line` non ha un oggetto `xyz`». With `label` there is
    the warning «`at:0.75` vale solo su un tubo, e `label` è un `text`».
19. **IDE and web** (on the second project) — `p4_fp_fit`, `p4_br_fit`
    Add a binding on y to `p4_fp_fit`.
    Expected result (a choice of the session, to confirm): the instance moves, but the branch stays where the instance
    is written. It is question 4 at the end.
20. **web and LVGL** — titles, captions, `p4_ide_1`, `p4_ide_2`, the labels of the 4 instances
    Switch the language en ↔ it.
    Correct if: each text changes language and stays in its box. On LVGL each text has 4 lines or less.

## Pipes ▸ Connections and fittings (v_p7, 04-12-2026)

Every pipe of this page has its ends on the nozzles of library symbols, on a different pipe (a branch), or on a free
end with an explicit end piece. The symbols keep the size of their viewBox, so each nozzle is d 10. With
`auto` (no `start_marker` or `end_marker`), a pipe gets on a nozzle the end piece of its style. It gets a reducer when
the body (the diameter × the width of the style) and the nozzle differ by more than 15 %. On a free end, `auto` puts
nothing.

1. **web and LVGL** — zone A, `p7_row_metal` … `p7_row_signal`, `p7_cv_*`
   Look at the 8 rows of zone A, between two check valves.
   Correct if: at the two ends of each row, metallo has a flange, inox a weld, coibentato a flange, pvc a union,
   flessibile a quick coupling, canale a collar, cavo a cable gland, segnale nothing. Each piece touches the valve and
   is out of its body. Web and LVGL are the same.
2. **web and LVGL** — `p7_row_insul` (7.5 px), `p7_row_cable` (18 px)
   Look at the bodies of coibentato and cavo.
   Correct if: the two bodies are 10 px (7.5 × 1.35, 18 × 0.55), the size of the nozzle, so there is no reducer.
   This is why the two rows set a `stroke_width`: without it, the body would be 13.5 px and 5.5 px, and `auto` would
   put a reducer.
3. **web and LVGL** — `p7_row_reducer`
   Look at the last row: metallo of 16 px on nozzles of 10 px.
   Correct if: a reducer at each end, from 16 px to the valve.
4. **web and LVGL** — `p7_b1`, `p7_b2`, `p7_tank1`, `p7_valve1`, `p7_pump1`
   Look at the line tank → valve → pump.
   Correct if: `p7_b1` has a flange on the tank and on the valve. `p7_b2` has a union on the valve
   (`start_marker: union`) and a weld on the pump (`end_marker: welded`): a different piece on each side.
5. **web and LVGL** — `p7_b3`
   Look at the 16 px pipe from the top of the pump to the filter.
   Correct if: a reducer on the pump and a reducer on the filter.
6. **web and LVGL** — `p7_b4`, `p7_b5`, `p7_valve2`
   Look at the inox pipe from the filter down to the second tank, and at the pvc branch on its vertical segment
   (`at:0.6`).
   Correct if: `p7_b4` has a weld at the two ends. The branch starts on the vertical segment and goes out to the left,
   to the valve. Its union at the joint is on the branch, immediately out of the body of `p7_b4`, not on its axis. A
   second union is on the valve.
7. **web and LVGL** — `p7_b6`, `p7_b10`
   Look at the two free ends: under the valve on the right, and under the tee.
   Correct if: each free end has a flange (`end_marker: flange`). The other end of `p7_b6` has a flange on the valve.
8. **web and LVGL** — `p7_b7`, `p7_b8`, `p7_b9`, `p7_tee`, `p7_valve3`, `p7_b11`
   Look at the return line: tank → hose → gear pump → tee → valve → back to the top of the first tank.
   Correct if: the hose has a quick coupling at the two ends. The tee has a flange on each of its three nozzles. The
   coibentato pipe (7.5 px) has a flange on the valve and on the top of the tank.
9. **IDE** (canvas) — any pipe of the page
   Select the pipe. Look at the section «Estremità e raccordi» / «Ends and fittings» of the properties panel.
   Correct if: «Inizio (raccordo o marker)» / «Start (fitting or marker)» and «Fine (raccordo o marker)» / «End
   (fitting or marker)» show a picture of the end piece. On `p7_b2` they show the union and the weld. The list of each
   field shows a picture of each piece.
10. **IDE** (canvas, on the second project) — `p7_valve1`
    Drag `p7_valve1` up by 40 px.
    Correct if: `p7_b1` and `p7_b2` follow the nozzles of the valve, and keep their end pieces.
11. **web and LVGL** — titles and captions
    Switch the language en ↔ it.
    Correct if: each text changes language and stays in its box. On LVGL each text has 4 lines or less.

## Tags ▸ Leaves of an instance (v_p5, phases C1, C2 and C3)

Three instances of the type `p5_pump`, with the nested type `p5_motor`:

- `p5_pump1`: history on. `member_history` turns off `pressure` and turns on `motor.temp`. `member_write_roles` opens
  `command` to Viewer and closes `setpoint` to Admin.
- `p5_pump2`: history off. `member_history` turns on only `flow` and `valve[1]`. No role for each leaf: `command`
  stays at Operator.
- `p5_pump3`: the reference, without maps. The root asks for Supervisor: `command` asks for Supervisor, `setpoint`
  (member: Viewer) does not.

Do the checks in their order. Do checks 1 to 7 before each change in the IDE. Do check 16 last.

1. **IDE** (Configurazione → Sicurezza → Utenti / Configuration → Security → Users) — `p5_intro`
   Make sure that the project has an Admin user (step 3 of «Before you start»). Save, or deploy. Log out, or open the
   viewer in a private window: an anonymous user is Viewer. Do not change a tag before the checks on the viewer.
   Correct if: with users, the locks of the checks below show. Without users there are no locks, because a project
   without users lets all users write.
2. **web and LVGL** — `p5_fp_pump1`, `p5_fp_pump2`, `p5_fp_pump3`
   Look at the 3 faceplates of the pumps.
   Correct if: flow, pressure, current and temperature of the motor change every second (script `p5_pumps_sim`). The
   values show the units, and the LED follows `command`. Web and LVGL are the same.
3. **web and LVGL** — `p5_trend_flow`, `p5_trend_press`, `p5_cap_trend_flow`, `p5_cap_trend_press`
   Do this check before each change in the IDE. Wait approximately 2 minutes. Reload the page (on the panel, go to a
   different page and come back).
   Correct if: only the lines with «recorded» start in the past: flow of P1, P2 and P3, temperature of the motor of
   P1, pressure of P3, current of P1 and current of P3. Temperature of the motor of P3, pressure of P1, pressure of P2
   and current of P2 start only from the reload.
4. **web and LVGL** (anonymous) — `p5_fp_pump1/cmd`, `p5_fp_pump1/sp`
   On pump 1, push «Run / stop». Then try the setpoint.
   Correct if: «Run / stop» has no lock and operates, because the instance opens the leaf to Viewer. The setpoint has
   a lock «Admin», because the instance closes the leaf, also if the member says Viewer. A touch on the setpoint
   opens the login.
5. **web and LVGL** (anonymous) — `p5_fp_pump2/cmd`, `p5_fp_pump2/sp`
   On pump 2, push «Run / stop». Then try the setpoint.
   Correct if: «Run / stop» has a lock «Operator» (no entry, thus Operator by default). The button stays full, a
   touch opens the login, and the LED and the flow do not change. The setpoint has no lock (Viewer from the member),
   and the write operates.
6. **web and LVGL** (anonymous) — `p5_fp_pump3/cmd`, `p5_fp_pump3/sp`
   On pump 3 (the reference, `write_min_role: Supervisor` on the root), push «Run / stop». Then try the setpoint.
   Correct if: «Run / stop» has a lock «Supervisor» from the root, and a touch opens the login. The setpoint has no
   lock, because the member wins over the root.
7. **web and LVGL** — `p5_fp_pump1`, `p5_fp_pump2`, `p5_fp_pump3`
   Log in as Admin. Do the commands on the 3 pumps again.
   Correct if: you see no lock, and all the writes operate. When `command` goes off, the flow of that pump goes to 0
   and the LED becomes grey.
8. **IDE** (Tags tab) — `p5_ide_c1`
   In the header of «Valore live» / «Live value», switch from «grezzo» / «raw» to «formattato» / «formatted» and
   back. Look at `p5_pump1.flow`, `p5_pump1.pressure`, `p5_pump1.motor.temp`, `p5_pump1.command`, `p5_pump1.state`
   and `p5.level`.
   Correct if: in raw mode, the flow shows 4 decimals (for example 45.0137) and the leaves show no unit. In formatted
   mode, the flow shows 1 decimal + l/min, and the pressure 2 decimals + bar. `motor.temp` shows the number as it is
   + °C, because the member has no decimals. `command` (true/false) and `state` (run/stop) are the same in the two
   modes. `p5.level` shows 1 decimal + %.
9. **IDE** (Tags tab) — `p5_ide_c1`
   Select formatted. Reload the page of the browser.
   Correct if: the column stays formatted (localStorage key `sws.tags.liveValueMode`).
10. **IDE** (Tags tab) — `p5_ide_c2`
    Open the instance `p5_pump1`. Look at the box «Storico» / «History» of each leaf.
    Correct if: `pressure` is off and `motor.temp` is on. The two have a blue border (choice of the instance). The
    other leaves follow the type and have no border.
11. **IDE** (Tags tab, CSV) — `p5_ide_c2`
    Export the CSV.
    Correct if: in the column `member_history`, `p5_pump1` = `motor.temp=true;pressure=false` and `p5_pump2` =
    `flow=true;valve[1]=true`.
12. **IDE** (Tags tab) — `p5_ide_c2`
    On `p5_pump1`, turn on `pressure`. Then turn it off again. You do not need to save.
    Correct if: with `pressure` on, the blue border goes away, because the value is the same as that of the type.
    With `pressure` off again, the border comes back. The map is the same as at the start.
13. **IDE** (Tags tab) — `p5_fp_pump2`, `p5_ide_c2`
    Open `p5_pump2` (history off on the root).
    Correct if: the history is on only for `flow` and `valve[1]`, the two with the blue border. The rest is off. You
    can examine `valve[1]` only here: no trend shows it.
14. **IDE** (Tags tab) — `p5_ide_c3`
    Open `p5_pump1`. Look at the menu of the role next to each leaf.
    Correct if: `command` = Viewer and `setpoint` = Admin, the two as choices of the instance. `p5_pump2` and
    `p5_pump3` have no entries.
15. **IDE** (Tags tab, CSV) — `p5_ide_c3`
    Look at the column `member_write_roles` in the exported CSV.
    Correct if: `p5_pump1` = `command=Viewer;setpoint=Admin`. The other pumps are empty.
16. **IDE** (on the second project: the import writes to the server immediately) — `p5_ide_c2`, `p5_ide_c3`
    Do this check last. In the exported CSV, change the cells of `p5_pump1`:
    `member_history` = `motor.temp=true;pressure=false;ghost=true` and
    `member_write_roles` = `command=Viewer;setpoint=Boss;ghost=Admin`. Import the CSV. Do not reload the IDE. Open the
    badge △ in the header.
    Correct if: there are 3 new warnings: «the history choice for `ghost` points to a leaf that does not exist», «the
    write role for `ghost` points to a leaf that does not exist» and «`Boss` for `setpoint` is not a role». The
    entries of the maps stay. The badge shows them immediately after the import (defect 16, fixed on 03-12-2026).

Note: the 3 boxes with the IDE checks (400 × 102, font 12) have 276 to 312 characters. On the LVGL panel, make sure
that the text is not cut.

## Tags ▸ Computed with a missing input (v_p10, 04-12-2026)

Three computed tags in `project.yaml`. `p10.ok` reads `p10.base` with `tags.get`. `p10.missing_get` reads
`p10.no_such_tag` with `tags.get`, and `p10.missing_index` reads `p10.no_such_tag_2` with `tags['…']`: these two
inputs do not exist, on purpose. Plan
[`docs/archive/2026-11-29-calcolati-con-ingressi-inesistenti.md`](../../../docs/archive/2026-11-29-calcolati-con-ingressi-inesistenti.md).

1. **web and LVGL** — `r_p10_base`, `r_p10_ok`, `o_p10_table`
   Look at `p10.base` (0..10 in 20 s) and `p10.ok`.
   Correct if: `p10.ok` is two times `p10.base`, it moves with it, and its quality is Good (green dot).
2. **web and LVGL** — `r_p10_get`, `r_p10_index`, `o_p10_table`
   Look at the two tags with a missing input.
   Correct if: the two are Bad: the mark «?» on the texts, a red dot in the column «Q» of the table. Before
   2.28.0-dev.23 they were Good.
3. **IDE** (validation of the project)
   Open the project, and look at the result of the validation.
   Correct if: there is a warning for each of the two tags: «il tag calcolato legge 1 tag che non esistono:
   `p10.no_such_tag`» (and `p10.no_such_tag_2`). There is no warning for `p10.ok`.
4. **IDE** (Configurazione → Tags / Configuration → Tags)
   Find `p10.missing_get` and `p10.missing_index` in the list. Click the ⚠ mark.
   Correct if: the two rows have the ⚠ mark, and `p10.ok` does not. The click opens the expression.
5. **IDE** (on the second project) — `p10.base`
   Rename `p10.base` with ✎ «Rinomina ovunque» / «Rename everywhere», for example to `p10.base2`.
   Correct if: the expression of `p10.ok` becomes `round(tags.get('p10.base2', 0) * 2, 2)`. `p10.ok` stays Good.
   The search of the uses of `p10.base` also finds `p10.ok`.
6. **web and LVGL** — the texts of the page
   Switch the language en ↔ it.
   Correct if: each text changes language and stays in its box.

## Tags ▸ A persistent tag (v_p10, block B, 05-12-2026)

A tag with `persistent: true` keeps its last value over a restart of the runtime. Plan
[`docs/archive/2026-12-05-tag-persistenti.md`](../../../docs/archive/2026-12-05-tag-persistenti.md). The script
`p10_persistent_count` raises `p10.persistent_count` by 1 every 5 s.

1. **web and LVGL** — `r_p10_persistent`
   Read the count. Wait 15 s. Restart the runtime (`systemctl --user restart sws-runtime` on the panel, or Stop and
   start of the local stack).
   Correct if: after the restart the count goes on from the value before (±3), it does not start again from 0. On the
   panel the file `persistent_values.json` is in the folder of the project.
2. **IDE** — Tags tab, `p10.persistent_count`, ⚙
   Correct if: the box «Persistente» / «Persistent» is on. Turn it off and save: after a restart the count starts
   again from 0. Turn it on again.
3. **IDE** — validation of the project
   Turn on «Persistent» on `p10.ok` (a computed tag) and validate.
   Correct if: a warning says that a computed tag does not keep its value. Turn it off again.

## Tags ▸ Energy (v_p10, block C, 05-12-2026)

The energy section of the project. Plan [`docs/plans/2026-11-01-gestione-energia.md`](../../../docs/plans/2026-11-01-gestione-energia.md),
phase 1. Three tags move by themselves: `p10.heater_w` (a power, 0..2000 W), `p10.lamp_kwh` (a cumulative counter that
starts again every 5 min) and `p10.house_w` (the house, 2500..3000 W). The group `v_room` holds `v_heater` and `v_lamp`.

1. **web and LVGL** — `r_p10_house`, `r_p10_room`, `r_p10_heater`, `r_p10_unattributed`
   Wait 3 minutes after the opening of the project.
   Correct if: the three totals grow every minute; «Heater now» follows the triangle 0..2000 W; «Not attributed» is
   House − Room (±0.002 kWh).
2. **web** — the same, after 6 minutes
   Correct if: the lamp counter started again (at 5 minutes) and Room did not go back: a counter that starts again
   adds, it does not subtract.
3. **IDE** — Configuration → Report → Energy / Energia
   Correct if: the house, the group Room and its two children are there; next to them the power and «today» live (on
   the panel, or from the cloud with the panel linked).
4. **runtime** — restart the runtime, then look again after 2 minutes
   Correct if: the totals go on from where they were (the database `energy.db` in the project folder keeps them).

## Energy ▸ The object «Energy» (v_p11, 06-12-2026)

The object `energy_view` on the energy section of the project. Plan
[`docs/plans/2026-11-01-gestione-energia.md`](../../../docs/plans/2026-11-01-gestione-energia.md), phase 2. It needs
`2.28.0-dev.31` or later. The house and the group `v_room` are the same as in «Tags ▸ Energy» (`v_p10`, block C).
Three more tags move by themselves: `p11.grid_w` (-1500..3000 W, + import), `p11.pv_w` (0..2500 W) and
`p11.battery_w` (-1000..1000 W, + charge). Since 2026-12-15 the LVGL panel draws the object too, without the flow
(plan [`docs/plans/2026-12-15-energy-view-lvgl.md`](../../../docs/plans/2026-12-15-energy-view-lvgl.md)): checks 9
to 13.

1. **web** — `o_p11_house`, the header
   Open `v_p11`.
   Correct if: the header shows «House», the buttons «Day», «Month» and «Year» with «Day» lit, and the date of
   today between ◀ and ▶. ▶ and «Today» are grey: the period is the current one.
2. **web** — `o_p11_house`, the tiles
   Wait 5 minutes after the opening of the project.
   Correct if: there are 6 tiles: «Consumption», «Import», «Export», «Production», «Self-consumption» and
   «Self-sufficiency». «Consumption» is the same as «House today» of `v_p10` (`r_p10_house`, ±0.01 kWh).
   «Self-sufficiency» is between 0 % and 100 %.
3. **web** — `o_p11_house`, the bars
   Look at the bar of the current hour for 2 minutes.
   Correct if: the bar grows each minute. It has a blue part (Room) and a grey part (Not attributed). A point on a
   bar shows the hour and the kWh. After one day of data, a dashed outline shows the same hour of yesterday.
4. **web** — `o_p11_house`, the flow
   Correct if: «Grid», «Production», «Battery» and «House» show a live power. The arrow of the grid points to the
   house when `p11.grid_w` is more than 0, and to the grid when it is less than 0. The arrow of the battery points to
   the battery when `p11.battery_w` is more than 0.
5. **web** — `o_p11_house`, the breakdown
   Push «Room ›».
   Correct if: the header shows «House › Room». The bars and the breakdown show «Heater» and «Lamp». The tiles show
   only «Consumption». Push «House» in the header: the object goes back to the house.
6. **web** — `o_p11_house`, the periods
   Push «Month», then push the bar of today. Then push ◀, ▶ and «Today».
   Correct if: «Month» shows one bar for each day of the month. The push on a bar opens «Day» on that date. ◀ and ▶
   move by one period. «Today» goes back to the current period.
7. **web** — `o_p11_room`
   Correct if: it starts from «Room» and «Month», without the flow. It is narrow, so the bars are above the
   breakdown.
8. **IDE** — the editor on `v_p11`, with the panel linked (or on the runtime of the panel)
   Select `o_p11_house`. In the panel of the properties, change «Nodo di partenza» / «Start node» to «Room», then
   back to «Casa (tutto)» / «House (all)».
   Correct if: the two objects show in the editor the same data as in the viewer (WYSIWYG), with no polling. The
   object changes to «Room» and back. The palette shows «Energia» / «Energy» in «Grafici» / «Charts», without the
   «L» badge.
9. **LVGL** — `o_p11_house`, the parts
   Open `v_p11` on the panel. Wait 5 minutes after the opening of the project.
   Correct if: the object shows the header, the 6 tiles, the bars and the breakdown, with the same numbers as the
   web (the panel writes the decimals with a point). There is no flow: this is correct, the flow is web only.
10. **LVGL** — `o_p11_house`, the periods
   Tap «Month», then ◀, then ▶, then «Year», then «Day».
   Correct if: «Month» shows one bar for each day. ◀ shows the month before; ▶ and «Today» become active. On the
   current period ▶ and «Today» are grey. Each button answers to one tap of a finger.
11. **LVGL** — `o_p11_house`, a bar
   Tap the bar of the current hour. Then tap it again.
   Correct if: the first tap writes the hour and the kWh of the bar above the bars, on the right («15:00: 0.03 kWh»),
   and the column becomes lighter. The value stays when the finger lifts. The second tap removes it. On the panel a
   tap on a bar does not open the smaller period: the buttons «Day», «Month» and «Year» do that.
12. **LVGL** — `o_p11_house`, the groups
   Tap the row «Room ›». Then tap «House» in the header.
   Correct if: the header shows «House › Room», the bars and the rows show «Heater» and «Lamp», and only the tile
   «Consumption» stays. «House» goes back. A row without «›» does nothing.
13. **LVGL** — `o_p11_room`
   Correct if: it starts from «Room» and «Month». It is narrow, so the bars are above the breakdown.

## Navigation and time ▸ Navigators (v_p8, 04-12-2026)

The shapes of `page_navigator` that came with 2.28.0-dev.23: `nav_lines` (1 to 4 rows, or columns when vertical) and
`nav_source: levels`. Plan
[`docs/archive/2026-11-24-navigatore-su-piu-righe.md`](../../../docs/archive/2026-11-24-navigatore-su-piu-righe.md).

1. **web and LVGL** — `o_p8_levels3`
   Look at A: `levels` on 3 rows.
   Correct if: row 1 has the 4 groups, with «Navigation and time» blue. Row 2 has «Navigators» (blue) and «Panel
   time». Row 3 is empty: this page has no sub-pages, and the space stays (decision 6).
2. **web and LVGL** — `o_p8_levels2c`
   Look at B: `levels` on 2 rows, `nav_fill: false`, buttons of 200 px, `nav_align: center`.
   Correct if: each row centres its own buttons: 4 buttons of 200 px in row 1, 2 in row 2 (decision 7).
3. **web and LVGL** — `o_p8_all3`
   Look at C: `all` on 3 rows, `nav_align: end`.
   Correct if: 14 buttons, 5 + 5 + 4, in reading order. The buttons stay in columns, and the short row is on the
   right.
4. **web and LVGL** — `o_p8_node2`
   Look at D: `children_of` `v_pipes` on 2 rows, buttons of 150 px, centred.
   Correct if: 3 buttons in row 1 and 2 in row 2. The second row is in the centre, under the first.
5. **web and LVGL** — `o_p8_vertical`
   Look at E: `all`, vertical, `nav_lines: 2`.
   Correct if: two columns of 7 buttons. The first column has the first 7 pages, from «Pipes» to «Tags».
6. **web and LVGL** — all the navigators of the page
   Push «Panel time» in a navigator, then come back.
   Correct if: on `v_p9` the footer lights «Panel time». Back on this page, no button of any navigator moved.
8. **IDE** (properties panel, on the second project) — `navigatore` of the frame, `o_p8_levels3`
   Open the frame. Select `navigatore` and clear «Prima riga in basso» / «First row at the bottom». Then set it on
   `o_p8_levels3`.
   Correct if: without the check box the groups go to the top row of the footer. With it, `o_p8_levels3` shows the
   groups in the bottom row, the pages in the middle and the empty row at the top. With one row the check box is not
   there.
7. **IDE** (properties panel, on the second project) — `o_p8_levels3`
   Select `o_p8_levels3`. Set «Righe» / «Rows» to 1, then set the source to a different value and back to
   «Livelli» / «Levels».
   Correct if: the field «Righe» / «Rows» is a list from 1 to 4. When you choose «Livelli» / «Levels» with one row,
   the panel sets 2 rows: one row would show only the groups. With the vertical orientation the field is «Colonne» /
   «Columns».
9. **web and LVGL** — `o_p8_drill` (F, `nav_source: drill`, 13-12-2026)
   Look at F. Push «‹ Back». Come back to this page from the footer, and push «Panel time» in F.
   Correct if: F is one line, also with `nav_lines: 3`: «‹ Back», «Navigators» (blue), «Panel time» and «Area anchor». «‹ Back»
   opens «Navigation and time» (`v_nav`); «Panel time» opens `v_p9`. With the content language English the text is
   «‹ Back», with Italian «‹ Indietro». Plan
   [`docs/plans/2026-12-13-quattro-semi-in-una-sessione.md`](../../../docs/plans/2026-12-13-quattro-semi-in-una-sessione.md),
   part 4.
10. **LVGL** — the footer of the frame, on this page
    Push «Navigation and time» in row 1 of the footer: it is blue, because it holds this page.
    Correct if: the panel opens `v_nav`, as the web does. Before 13-12-2026 a lit button did nothing on LVGL. The
    button of the page you are on («Navigators» in row 2) still does nothing.
11. **IDE** (properties panel, on the second project) — `o_p8_drill`
    Select `o_p8_drill`. Open the list «Sorgente» / «Source».
    Correct if: «Riga singola: scende nell'albero» / «Single line: goes down the tree» is the first item and is
    chosen. There is no field «Righe» / «Rows». There is a field «Testo di «indietro»» / «Text of «back»»: a text
    written there replaces «‹ Back» on web and LVGL. A new navigator from the palette has the same source.

## Navigation and time ▸ Area anchor (v_p33, IDE, 16-12-2026)

When the frame changes, the IDE moves the objects of the pages that use it. Plan
[`docs/plans/2026-11-11-oggetti-agganciati-all-area-della-cornice.md`](../../../docs/plans/2026-11-11-oggetti-agganciati-all-area-della-cornice.md).
The field `area_anchor` of an object lists the edges of the free area that the object follows: `top`, `bottom`,
`left`, `right`. Only the IDE uses the field: the web viewer and the LVGL panel draw `x` and `y` as written. The free
area of the frame `cornice` goes from y 56 to y 740. Do these checks on a **copy** of the project: «Adapt pages» moves
the objects of every page that uses the frame.

1. **IDE** — a copy, the frame `cornice`, properties «Bands»
   Open the frame. Set the header height to 80 and the footer height to 100.
   Correct if: a box with an orange border shows below the two bands. It says that the free area changed from
   1280 × 684 px (start at 56) to 1280 × 620 px (start at 80), and how many pages use the frame. It has the buttons
   «Adapt N pages» and «Keep the pages as they are». The pages did not change.
2. **IDE** — the same box, then `v_p33`
   Push «Adapt N pages». Open `v_p33`.
   Correct if: `o_p33_free` (A) is at y 164 (it was at 140). `o_p33_bottom` (B) is at y 600 (it was at 640).
   `o_p33_stretch` (C) is at y 164 with height 526 (it was 140 and 590). `o_p33_corner` (D) is at y 610, x 980.
   `o_p33_fill` (E) is at y 80 with height 620. No object is under the header or under the footer.
3. **IDE** — after check 2
   Push Ctrl+Z one time.
   Correct if: the objects of `v_p33` and of the other pages are back in their first positions. The frame keeps the
   new heights. A second Ctrl+Z puts the footer back to 60.
4. **IDE** — a new copy, the frame `cornice`
   Set the header height to 80. Push «Keep the pages as they are».
   Correct if: the box goes away and no object moved. The objects at the top of the pages are orange: they are in the
   header.
5. **IDE** — `v_p33`, `o_p33_free`, the section «Area anchor» of the properties panel
   Open the section. Set «Bottom edge» and clear «Top edge». Then set «Top edge» and clear «Bottom edge».
   Correct if: the section shows only on a page that has a frame. With «Bottom edge» the file has
   `area_anchor: [bottom, left]`. With top and left only, the line `area_anchor` goes away.
6. **IDE** — `v_p33`, a new rectangle
   Draw a rectangle. Move it near the dashed line of the footer, then near the bottom right corner of the free area.
   Correct if: the bottom edge of the rectangle snaps to the line of the footer (y 740), with a guide line. When you
   drop it in the corner, the section «Area anchor» shows «Bottom edge» and «Right edge». An object dropped in the top
   left corner gets no anchor.
7. **web and LVGL** — `v_p33`, the project as it is in the template
   Open the page on the two engines.
   Correct if: the five rectangles are in the same positions as in the IDE. `area_anchor` changes nothing at runtime.

## Navigation and time ▸ Panel time (v_p9, 04-12-2026)

The times of the pages use the time of the panel, on the web and on LVGL. Plan
[`docs/archive/2026-12-01-datetime-in-ora-locale-nei-widget.md`](../../../docs/archive/2026-12-01-datetime-in-ora-locale-nei-widget.md).
The script `p9_time_sim` writes two fixed instants every second: `p9.winter` = 2026-01-15 12:00:00 UTC and
`p9.summer` = 2026-07-15 12:00:00 UTC, in ms.

Before the checks, read the time zone of the panel: `timedatectl` on the panel, or Configurazione → Istanza → Device
→ Stato / Configuration → Instance → Device → Status. The expected times below are for Europe/Rome.

1. **web and LVGL** — `r_p9_w_dt`, `r_p9_w_utc`, `r_p9_s_dt`, `r_p9_s_utc`
   Read the four rows of zone A.
   Correct if: «Winter: 2026-01-15 13:00:00», «Winter, UTC: 2026-01-15 12:00:00», «Summer: 2026-07-15 14:00:00»,
   «Summer, UTC: 2026-07-15 12:00:00». The panel time knows the daylight saving time: +1 h in winter, +2 h in summer.
2. **web and LVGL** — `r_p9_s_date`, `r_p9_s_time`, `r_p9_s_time_utc`
   Read the three rows below.
   Correct if: «2026-07-15», «14:00:00», «12:00:00».
3. **web** (a browser in a different time zone) — zone A
   On the PC, set a different time zone (for example America/New_York), or open the browser with `TZ=America/New_York`.
   Reload the page.
   Correct if: the times stay the same as in check 1. The web uses the time zone of the panel, not that of the
   browser.
4. **web and LVGL** — `o_p9_clock`, `o_p9_table`, `o_p9_trend`
   Compare the clock of the page, the column «Time» of the table and the right end of the axis of the trend with the
   clock of the operating system of the panel (`date` on the panel).
   Correct if: the four times are the same, ±1 minute. Before 2.28.0-dev.23 the LVGL viewer was in UTC: on a panel in
   Europe/Rome its times were 1 h behind (2 h in summer).
5. **web and LVGL** — `o_p9_table`, row «Summer (p9.summer)»
   Read the value of the row.
   Correct if: «14:00:00»: the format `{value:time}` of a table row uses the time of the panel too.
6. **LVGL** (panel updated from 2.28.0-dev.22) — `o_p9_clock`
   Before the update, write down the time of the clock of a page. After the update, compare again.
   Correct if: after the update the LVGL clock and the time of the operating system are the same (quadlet 9 of the
   viewer, `Timezone=local`).

## Pending checks ▸ Object style (v_p35 and v_p36, 17-12-2026)

The project object style (`project.object_style`) gives one look to all the object types. Plan
[`docs/plans/2026-10-30-stile-grafico-di-progetto.md`](../../../docs/plans/2026-10-30-stile-grafico-di-progetto.md),
phase S5. The tables of the four styles are in `editor/src/objectStyles.json`. They govern 34 types, and some
fields of each type. The order is: the field of the object, then the table of the style, then the default of today.
A project without `object_style` draws as `classic`.

`v_p35` has one object of each of the 34 types, in four rows: commands, indicators, charts and tables, alarms with
the grid and the shapes. No object writes a governed field, so each object follows the style. A caption above each
object gives its type. The row B has seven types again, each with one governed field set by hand: the caption gives
the field and its value. `v_p36` («Object style, light page») has the same objects on a light background
(`#f1f5f9`). Many rules of the tables are a pair: one value for a dark page and one for a light page. The tone of the
page selects the value.

The tags move by themselves: `p35.level` (0..100 in 30 s), `p35.flow` (10..90 in 50 s), `p35.run` (0 and 1 every
3 s) and `p35.mode` (0 and 2 every 4 s). The button, the checkbox, the radio, the setpoint and the sliders write
`p35.cmd`, `p35.select` and `p35.sp`. The alarm objects show the two alarms of `v_p14`.

**Do not set the style in the first project.** The project of the template has no `object_style`. Do the checks
that choose a style in the second project (step 8 of «Before you start»), then deploy that project to the panel.

1. **web and LVGL** — `v_p35` and `v_p36`, the project as it comes from the template
   Open «Object style», then push «Light page».
   Correct if: on `v_p35` each object looks as on the other pages of the validator: the look of `classic` on a
   dark page. On `v_p36` the surfaces are light: the boxes of kpi_tile, clock, table, data_log, recipe_panel,
   alarm_history, the background of trend, bar_chart, pie_chart, xy_plot and alarm_viewer, the track of
   progress_bar, the fill of navbutton, page_navigator, lang_selector, lang_button and alarm_bell. The texts inside
   them are dark and you can read them.
   The clock of the header (`data_ora` of the frame) takes the tone of the dark header, not of the page
   (`tone_from_surface`, 17-12-2026): with `classic` it has no box, and its light text is on the dark header. The
   clock in the page, on the light background, has a light box with dark text. Look also at `v_p27` and `v_p30`.
2. **IDE** — the second project, Configurazione → Progetto → Stile, section «Oggetti» / Configuration → Project →
   Style, section «Objects»
   Look at the list of the styles and at the preview. Choose «ISA-101» and push Save, at the top right.
   Correct if: the list has four styles: «Classic», «ISA-101», «Home» and «Industrial». «Classic» is selected. The
   preview shows the draft on a dark page and on a light page before the save. After the save a green bar confirms.
   The file `project.yaml` has `object_style:` with `name: isa101`. Choose «Classic» and save: the key goes away
   from the file.
3. **web and LVGL** — `v_p35` and `v_p36`, the style `isa101`
   Choose «ISA-101» and save. Deploy the project. Open the two pages.
   Correct if: on the two pages the objects are grey. The clock of the header has a dark box (`#1e293b`) on the
   two pages, also on the light page. The button is flat, grey, with white text and no border. The
   led has no green: on the dark page it is light when on and dark when off, on the light page it is the opposite.
   The gauge is the style «ISA», the slider is the style «isa», the pipe is the style «flat». Colour stays only on
   the values and on the alarms (the state lamp, the text list, the alarm signs).
4. **web and LVGL** — `v_p35` and `v_p36`, the style `home`
   Choose «Home» and save. Deploy the project. Open the two pages.
   Correct if: the accent is teal (`#14b8a6` on the dark page, `#0d9488` on the light page): the button, the border
   of the navbutton, the active button of page_navigator, the gauge (style «arc»), the slider (style «pillola») and
   the pipe (style «tube»). The fill of progress_bar is `#0d9488` on the two pages. The corners are round. The text
   on a teal button is dark blue on the dark page and white on the light page.
5. **web and LVGL** — `v_p35` and `v_p36`, the style `industrial`
   Choose «Industrial» and save. Deploy the project. Open the two pages.
   Correct if: the boxes are grey-blue and the accent is blue (`#3b82f6` on the dark page, `#2563eb` on the light
   page). The corners are sharp, and the button has a thin border. The gauge is the style «instrument», the slider
   is the style «piastra», the pipe is the style «metallo».
6. **web and LVGL** — the row B of `v_p35` and `v_p36`, with each of the four styles
   Look at the seven objects of row B while you change the style.
   Correct if: the field in the caption does not change: the red button (`fill #b91c1c`), the purple led (on
   `#a855f7`, off `#3b0764`), the orange rectangle with a yellow border, the pink fill of the progress bar, the brown
   box of the kpi tile, the gauge «ring» and the pipe «inox». No style uses these values. The other fields of these
   objects follow the style, as in the rows above (for example the colour of the text of the button and the track of
   the progress bar).
   ⚠ **open point** (17-12-2026): with `home` on `v_p35` the text of the red button is dark blue (`#0f172a`, the
   text colour of `home` for its teal button). Dark blue on red is hard to read. The maintainer decides the rule
   (plan, question 8).
7. **web and LVGL** — the grid of `v_p35` and `v_p36`
   Look at the grid while you change the style.
   Correct if: the border of the grid, the led and the rectangle in its cells follow the style, as the led and the
   rectangle out of the grid.
8. **IDE** — the second project, `v_p35` and `v_p36` in Modifica / Edit
   With each style, open the two pages in the editor.
   Correct if: the canvas of the editor shows the same look as the web viewer (WYSIWYG). Then add a new button and a
   new led to `v_p35` and save the page: the file has no `fill`, `color`, `on_color` and `off_color` for the two new
   objects, and they follow the style.
9. **LVGL** — the same pages, the known differences between the engines
   Compare the two engines.
   Correct if: the two engines show the same colours and corners of the style. These differences were there before
   the style (17-12-2026), and they are not defects of this check:
   - only the web viewer draws the border of the progress bar;
   - the ellipse is a pill on LVGL;
   - with `classic` the active button of page_navigator is the brand colour on the web and `#3b82f6` on LVGL;
   - lang_selector without a fill is `#334155` on the web and `#1e293b` on LVGL;
   - the slider with no value (`p35.sp` empty) is grey on the web and full on LVGL.

## Pending checks ▸ Symbol blend (v_p34, 16-12-2026)

A signal part with `blend: true` passes from one photo to the next in proportion to its input. Plan
[`docs/plans/2026-12-02-dissolvenza-fra-le-foto-del-simbolo.md`](../../../docs/plans/2026-12-02-dissolvenza-fra-le-foto-del-simbolo.md).
Only the entries with `value_min` and `value_max` take part, in the order of `value_min`. Inside the range of an
entry, the look of the next entry is drawn over it. Its opacity is the position of the input in the range, from 0 to
1. The last range does not blend. The two symbols `prj:p34-sky-blend` and `prj:p34-sky-steps` have the same three
photos: night as drawn (0–40), dawn (40–80) and day (80–101).

**Only the web viewer draws the blend.** The LVGL panel changes the photo in steps, with `blend` or without it. This
is the decision of the maintainer of 16-12-2026, until phase D4 of the plan measures the cost on a panel.

1. **web** — `o_p34_blend` (A) and `o_p34_steps` (B), tag `p34.light`
   Look at A and B for 40 s. The text below each symbol shows the value.
   Correct if: A passes from night to dawn and from dawn to day with no jump. At 20 the sky of A is half night and
   half dawn. B shows the night until 39, the dawn from 40 and the day from 80: two jumps. Above 80 A and B are
   equal.
2. **web** — `o_p34_manual` (C), `o_p34_slider`
   Set the slider to 0, 20, 40, 60, 80 and 100.
   Correct if: at 0 only the night. At 20 night and dawn, half and half. At 40 only the dawn. At 60 dawn and day, half
   and half. At 80 and at 100 only the day.
3. **LVGL** — the same page
   Look at A, B and C. Move the slider.
   Correct if: the three symbols draw the photos in steps, as B does on the web. There is no error in the log of the
   panel. This is correct until phase D4.
4. **IDE** — a copy of the project, the symbol `p34-sky-blend`, the tab «Piece» of the symbol editor
   Select the photo of the symbol. Look at the entries of the signal.
   Correct if: the box «Blend between entries» is set. Below it a note says that on the LVGL panel the change is in
   steps. On `p34-sky-steps` the box is clear and there is no note.
5. **IDE** — the same symbol, the tab «Try»
   Move the slider of the part `light`. Then choose an entry in the list above it.
   Correct if: the slider goes from 0 to 101 and shows its value. The photos mix while the slider moves, and the list
   shows the range of the value. When you choose an entry in the list, the symbol shows the photo of that entry and
   the slider goes to the middle of its range.
6. **IDE** — a copy, the symbol `p34-sky-blend`
   Clear «Blend between entries», then set it again. Delete two of the three entries and save.
   Correct if: without the box the file has no line `blend`. With the box and one range only, the save gives the
   error «blend needs at least two entries with a minimum and a maximum».

## Pending checks ▸ Symbols and quality (v_p6)

The page `v_p6` does not check a phase of a plan. It checks older items of
[`docs/COLLAUDI_IN_SOSPESO.md`](../../../docs/COLLAUDI_IN_SOSPESO.md) that a template can check: thus they do not wait
for a plant in service or for a project of a customer. Each check below gives the section of `COLLAUDI_IN_SOSPESO.md` that
it closes. In that file each item has the mark « → `sws-validator`, v_p6» at the end: search for it. When a check
passes, `/test-changes` ticks the item in that file.

The page has 44 objects in 6 blocks. Each block has a caption that says what is correct.

- **A** — a project symbol (`prj:p6-value-display`): a value with «Visibile solo quando…» / «Visible only when…», a
  lamp that follows an input, a port of its own with a pipe. Then a pump of the library that moves with its pipe.
- **B** — the photos in a symbol (`prj:p6-photo-screen`): a signal with two photos, the value over the photo, a photo
  cut to a shape, a group, a glow. Then an image object and an image that nothing uses.
- **C** — the effects (`prj:p6-effects`), the animated pieces (`prj:p6-anim-pieces`) and the popup of the faceplate
  `p6_value`.
- **D** — the Bad quality without a device: `p6.calc` divides by zero on command.
- **E** — the history: a trend of 24 h, a time-weighted mean, mini trends that stay still and with peaks.
- **F** — the setpoints, a critical command with the reason, an increment, a reset and the stale sign.

Rules of this page:

1. Do the IDE checks that change something in the second project (step 8 of «Before you start»): names, ports, the
   expression of `p6.calc`, images, navigator, colour of the tick.
2. Do the checks with live values or with the history in the editor in the IDE of the runtime: port 7444 of the
   panel, or `./scripts/start_runtime.sh` on the local computer. The IDE of the cloud does not get the live values
   and has no history.
3. Do the checks of `p6.slow` in this order: the weighted mean (check 16), the stale (check 21), the commands
   (check 22).
4. The critical commands (`o_p6_crit_btn`, `o_p6_sp_crit`) ask for the password of the Admin user of step 3.
5. All the commands of the page write tags with `write_min_role: Viewer`. The limit R7 of `check_templates.sh` (3
   commands above Viewer) does not change.

The checks:

1. **web and LVGL** — `o_p6_display`, `p6.running`, `p6.pressure`
   Closes: Collaudo 2.28.0-dev.21 and Collaudo 2.28.0-dev.13.
   Open the page «Symbols and quality». Look at the display of block A for 20 s.
   Correct if: `p6.running` changes every 5 s. On: the green lamp comes on, and the pressure shows in red, in seven
   segments, with 1 decimal and «bar». Off: the lamp is off and there is no number. Web and panel are the same.
2. **IDE** (properties panel and symbol editor, second project) — `o_p6_display`
   Closes: Collaudo 2.28.0-dev.21.
   Select `o_p6_display` and open «Collegamenti ▸ Parti» / «Links ▸ Parts». Open «Modifica simbolo» / «Edit symbol»
   and select the piece `lamp-run`. Open «Prova» / «Try» and change `running`.
   Correct if: `lamp-run` has no row, and the row of `running` says «Muove anche: lamp-run» / «Also moves:
   lamp-run». The piece shows «Segue l'ingresso» / «Follows the input» → `running`. In «Prova» / «Try» the lamp
   comes on with `running`.
3. **IDE** (symbol editor, second project) — `o_p6_display`
   Closes: Collaudo 2.28.0-dev.13 and Collaudo 2.28.0-dev.16.
   Open «Modifica simbolo» / «Edit symbol» on `o_p6_display`. Select the input `running`, then the port `n-left`.
   Push «Struttura ▸ Ingressi ▸ Aggiungi ▸ Valore» / «Structure ▸ Inputs ▸ Add ▸ Value». In the part `value`, change
   font, colour, alignment, decimals, unit and «Visibile solo quando…» / «Visible only when…». In «Prova» / «Try»,
   write a number.
   Correct if: below the name of the input and of the port, and in the question for the name, there is «Solo lettere
   minuscole, cifre e «-»» / «Only lowercase letters, digits and «-»». The new value asks for the name and shows
   «--». Each property changes what you see. In «Prova» / «Try» the number shows.
4. **web and LVGL, then IDE** (second project) — `o_p6_display`, `o_p6_display_pipe` (`to_port: n-left`)
   Closes: Editor dei simboli fase 2.
   Look at the grey pipe on the left of the display, on the web and on the panel. In the IDE, open «Modifica
   simbolo» / «Edit symbol», move the port `n-left` down and save. Rename the port. Try to delete it and push
   «Annulla» / «Cancel». Change the width with «scala il disegno» / «scales the drawing» on.
   Correct if: the pipe ends on the left port, the same on the web and on LVGL. The end of the pipe follows the
   moved port. The rename asks for a confirmation, and the pipe follows the new name. The delete says that the pipe
   will end at the centre. The scale moves the port, and the pipe follows it.
5. **web and LVGL, then IDE** (second project) — `o_p6_pump_move`, `o_p6_pump_pipe`
   Closes: Il viewer leggero (the pipe that follows the pump) and Editor dei simboli fase 2.
   Look at the pump of block A for 20 s. In the IDE, open «Modifica simbolo» / «Edit symbol» on the pump. Look at the
   ports and at «Attacchi dei tubi» / «Pipe ports», then save.
   Correct if: the pump goes from x 200 to x 380 and back. The end of the metal pipe stays on the left port, on the
   two engines. The ports have the names they had before (`n-left`…), and «Attacchi dei tubi» / «Pipe ports» says 1
   pipe. After the save, the pipe stays joined.
6. **web, LVGL and IDE** («Prova» / «Try») — `o_p6_photo`, `o_p6_screen_cb`, `p6.screen`
   Closes: Collaudo 2.26.0-rc.23 and Collaudo 2.28.0-dev.21.
   Tick and untick «Screen on» on the web and on the panel. In the IDE, open «Modifica simbolo» / «Edit symbol» on
   `o_p6_photo`, then «Prova» / «Try». Select the entry `true` of the signal `screen` and write a value in
   `reading`.
   Correct if: on, the photo changes from `p6-off` (dark) to `p6-on` (blue), the yellow pressure is over the photo,
   and the green LED has the glow. Off: the photo is dark and there is no value. In «Prova» / «Try» the value is over
   the photo that is on.
7. **IDE** (symbol editor, second project) — `prj:p6-photo-screen`
   Closes: Residui rc.30, points A5, A6, A7 and A11.
   The round photo at the top left is cut to a circle, with the material steel, the orange outline `#f59e0b` and the
   group `badge`. Select it and push «Togli ritaglio» / «Remove the cut». Cut a photo with the green circle of the
   group `led`, which has the glow. Turn and mirror the photo with the shapes («Ruota e rifletti» / «Turn and
   flip»). Make a shape, save, and open again.
   Correct if: «Togli ritaglio» / «Remove the cut» gives back the circle with the material steel, the orange outline
   and the group `badge`. The cut with the shape of the glow removes the glow that has no shapes after the cut. Turn
   and mirror turn the photo with the shapes. After the save, the new shape is not «new» any more.
8. **IDE** («Prova» / «Try» and canvas), **web and LVGL** — `o_p6_fx`, `p6.fx_fire`, `p6.fx_pump`
   Closes: Collaudo 2.26.0-rc.23.
   Look at `o_p6_fx` for 20 s on the web and on the panel. In the IDE, turn on the effects preview («Effetti» /
   «Effects» in the toolbar). Open «Modifica simbolo» / «Edit symbol», then «Prova» / «Try» with «Anima» /
   «Animate», and change `fire` and `pump`.
   Correct if: with `fire` (every 8 s) the flame flickers and there is smoke. With `pump` (every 5 s) there are the
   light blue glow and the bubbles. When off, the effects go away. The result is the same in «Prova» / «Try», on the
   canvas with the preview, in the viewer and on the panel.
9. **LVGL and web, then IDE** (second project) — `o_p6_anim`, `r_p6_step`
   Closes: Le animazioni dei simboli.
   Look at `o_p6_anim` and at the text of the step. In the log of the LVGL viewer, find the line «animations: … KB of
   … KB». In the IDE, open «Modifica simbolo» / «Edit symbol» and rename the piece `fan`.
   Correct if: with `p6.running` true, the impeller turns and the motor vibrates. Level and gate follow `p6.wave`.
   The signal is green at 1, red and flashing from 2 to 9, and hidden at 0. Web and LVGL are the same, and the line
   of the log is there. The rename asks for a confirmation, and the link to `p6.running` follows the new name.
10. **web and LVGL** — `o_p6_popup_btn`, faceplate `p6_value` on `p6.fast`
    Closes: Il viewer leggero, the part of the popup.
    Push «Open the faceplate» and look at the value. Close the popup, go to a different page, come back and open the
    popup again.
    Correct if: the popup shows `p6.fast` that goes up and down (from 0 to 50 in 120 s), also after the change of
    page.
11. **LVGL (mainly) and web** — `o_p6_bad_btn`, `o_p6_bad_fp`, `o_p6_bad_pump`, `o_p6_bad_led`, `o_p6_bad_kpi`,
    `o_p6_bad_table`, `r_p6_bad_start`, `r_p6_bad_middle`, `r_p6_bad_end`, `p6.calc`
    Closes: Collaudo 2.28.0-dev.7, Collaudo 2.26.0-rc.12 and CRA sessione 2.
    Push «Make Bad / Good» and confirm. Look at block D. Read the log of the runtime. Push again and confirm.
    Correct if: with Bad, the faceplate, the pump, the LED, the kpi, the three texts and the first row of the table
    are grey, with «?» and the red dot. The value stays the last good value. The row of `p6.fast` stays Good. The dot
    of the centred text and of the right-aligned text does not cover the letters. The log says «derived tag eval
    error» only one time. Good again: all goes back to normal.
12. **IDE and runtime** (second project) — `p6.calc`
    Closes: CRA sessione 2, the part of the forbidden expression.
    This check sends the second project to the panel: at the end, deploy the first project again. In Configurazione ▸
    Tag / Configuration ▸ Tags, change the expression of `p6.calc` into two lines: `import math` and
    `math.floor(tags['p6.fast'])`. Save and deploy. Look at block D and at the log.
    Correct if: `p6.calc` becomes Bad with the last value. The log says it only one time, not at each change of
    `p6.fast`.
    The template cannot hold this expression: the test `the_expressions_of_the_templates_still_run` refuses it.
13. **IDE of the runtime** (port 7444 of the panel, or `start_runtime.sh` on the local computer; not the IDE of the
    cloud, which does not get the live values) — `o_p6_bad_table`, `o_p6_bad_led`
    Closes: Collaudo del 29-11-2026 (nit).
    Make `p6.calc` Bad from the viewer with «Make Bad / Good». Open the page `v_p6` in the editor of that IDE. Turn
    the effects preview («Effetti» / «Effects» in the toolbar) on and off.
    Correct if: the table and the LED show the «?» only with the effects preview on.
14. **LVGL and web** — `r_p6_bad_start`, `r_p6_bad_middle`, `r_p6_bad_end`
    Closes: Collaudo 2.26.0-rc.15.
    Compare the three texts without a box on the web and on the panel.
    Correct if: each text is on its y, at the same place on the two engines. The first text (start) starts at x 30,
    the second text (middle) is centred on x 115, and the third text (end) ends at x 200.
15. **web and LVGL** — `o_p6_trend`, `p6.slow`, `p6.fast`
    Closes: Collaudo del 29-11-2026.
    Immediately after the deploy, look at the trend of 24 h. After 5 minutes, reload the page and look again.
    Correct if: the two lines start where the history starts. There is no ramp from 0 from the left edge.
16. **LVGL, web and IDE of the runtime** (port 7444 or `start_runtime.sh`; the IDE of the cloud has no history) —
    `o_p6_kpi_mean` (on `p6.slow`), `o_p6_inc_btn`, `o_p6_reset_btn`
    Closes: Collaudo 2.28.0-dev.9, the part of the time-weighted mean, and Collaudo 2.28.0-dev.10
   .
    Do not touch `p6.slow` for a minimum of 1 h after the deploy, or after «Slow to 0». Write down «avg 1 h» of the
    kpi «Weighted mean». Push «+10 slow» 4 times in 3 s. Look at «avg 1 h» for 1 minute on the panel, in the viewer
    and in the editor: it updates every 30 s.
    Correct if: below the value there is «avg 1 h: … l/min», with the change at the top right, the same on the three.
    After the clicks the value goes up by 40, but «avg 1 h» stays near the value before (less than 1 more). Then it
    goes up slowly, approximately 0.7 each minute.
    Wrong if: «avg 1 h» goes up immediately by approximately 10. That is the simple mean of the samples: 6 beats of
    the history plus the 4 clicks.
17. **LVGL and web** — `o_p6_kpi_still`, `o_p6_spark_still`, `o_p6_spark_peak`
    Closes: Collaudo 2.26.0-rc.15 and Il viewer leggero.
    Look at the mini trends for 2 minutes, on the two engines.
    Correct if: the kpi that stays still (42.0) and the green sparkline have the line at the middle, and they scroll
    with a value that does not change. The pink sparkline keeps the peaks of 80 every 30 s. Lines and labels stay in
    the box.
18. **LVGL and web** — `o_p6_sp`, `o_p6_sp_never`, `o_p6_sp_crit`
    Closes: Il setpoint sul pannello LVGL come sul web.
    Look at the three rows. On the first setpoint, open the keypad, write 2 and push the tick. Write 6, push the tick
    and confirm. Push each key, also «Cancel». On the third setpoint, write 7 and push the tick.
    Correct if: each row has the label, «Current: … bar», the field as wide as the space to the buttons, and the grey
    keyboard. The first setpoint has the green tick (`#16a34a`). The second and the third setpoints have the orange
    tick, dimmed until the field changes. The rows do not cover each other and do not cover the buttons on the right.
    With 2, «Below the minimum (3)» shows, and there is no write. With 6, the confirmation shows, then the setpoint
    writes and closes. The keypad is above the buttons, and all the keys operate. The third setpoint asks for the
    password. The second setpoint (`p6.sp_never`, never written) shows «—» and the empty field.
19. **IDE** (second project), **then web and LVGL** — `o_p6_sp`
    Closes: Il setpoint sul pannello LVGL come sul web (the colour of the tick).
    This check sends the second project to the panel: at the end, deploy the first project again. Select `o_p6_sp`.
    In the properties panel, change the colour of the tick (`confirm_fill`), for example to `#7c3aed`. Deploy. Look
    at the row and open the keypad, on the web and on the panel.
    Correct if: the tick has the new colour in the row and in the keypad, on the two engines.
20. **LVGL and web** (with the Admin user of step 3) — `o_p6_crit_btn`, `p6.pulse`
    Closes: Collaudo 2.26.0-rc.15, L'occhio sulle password and La tastiera a 5 righe (line
    901, the part of the reason).
    Push «Critical pulse» and write a wrong password. Try again with the correct password and a reason. On the panel,
    set the keyboard to 5 rows. On the web, use the eye of the password. Open the command again.
    Correct if: with the wrong password, «Comando non eseguito: password errata» shows. With the correct password, the
    command asks for the reason, writes true and then false, and the reason goes into the audit. There is no yes/no
    question. On the web, the eye shows the password, and the next time the password starts hidden again. On the
    panel, the keyboard opens again with 5 rows.
21. **LVGL and web** — `o_p6_stale_pump`, `o_p6_stale_blink`, `o_p6_inc_btn`, `r_p6_live`
    Closes: Tastiera e grigio sui simboli and Il viewer leggero (the badge of the stale).
    Do this check after check 16. Look at the two pumps: `p6.slow` does not change. Push «+10 slow». Look at the pumps
    and at the text «Live» for 15 s.
    Correct if: when `p6.slow` has not changed for more than 10 s, the pumps are grey, also in the layers, with the
    hourglass. After the click they go back to normal for 10 s, then they are grey again. The second pump always
    breathes (soft blink), and when grey it breathes in grey. «Live» (`p6.fast`) never has the hourglass.
22. **web and LVGL** — `o_p6_bad_btn`, `o_p6_inc_btn`, `o_p6_reset_btn`, `o_p6_screen_cb`
    Closes: Il viewer leggero (the commands).
    Do this check last of the checks of block F. Push «Make Bad / Good» two times. Push «+10 slow» until 100, then
    one more time. Push «Slow to 0». Tick and untick «Screen on».
    Correct if: the toggle asks for a confirmation, starts from the current value and inverts it. The increment adds
    10 and stops at 100. «Slow to 0» writes 0: thus the checks of the stale and of the mean start again without a
    deploy. The checkbox writes true and false.
23. **IDE** (second project) — `o_p6_image`, `p6-photo.png`, `p6-spare.png`, `prj:p6-photo-screen`
    Closes: La libreria immagini and Collaudo 2.26.0-rc.23.
    Open Configurazione ▸ Risorse ▸ «Apri la libreria immagini» / Configuration ▸ Resources ▸ «Open the image
    library». Look at the uses of `p6-photo.png`. Rename `p6-photo.png`. Replace `p6-spare.png`. Try to delete
    `p6-photo.png`. Select `o_p6_image`.
    Correct if: `p6-photo.png` is used «nel simbolo Schermo con foto (p6)» / «in the symbol Screen with photos (p6)»
    and in the page. `p6-spare.png` is «non usata» / «unused». There is the total against the 8 MB. After the rename,
    the page and the symbol still show the photo. The delete gives a warning with the count of the uses.
    `o_p6_image` shows the thumbnail, the name and «Cambia…» / «Change…».
24. **IDE** (symbol editor, second project) — `o_p6_display` or `o_p6_fx`
    Closes: Collaudo 2.26.0-rc.23.
    Open «Modifica simbolo» / «Edit symbol», change a shape and push «Chiudi» / «Close». Select, one time each,
    «Annulla» / «Cancel», «Esci senza salvare» / «Leave without saving» and «Salva e chiudi» / «Save and close».
    Open again, change a shape and push Esc. Put an error (an empty name of an input) and push «Chiudi» / «Close».
    Correct if: «Annulla» / «Cancel» stays in the editor. «Esci senza salvare» / «Leave without saving» discards the
    change. «Salva e chiudi» / «Save and close» keeps it. Esc is the same as «Esci senza salvare» / «Leave without
    saving». With an error, there is no «Salva» / «Save».
25. **IDE** (second project) — `o_p6_pump_move`, `o_p6_anim`; `o_tank` and `o_valve` of `v_p2`
    Closes: Editor dei simboli fase 2 and, in part, La galleria dei simboli.
    Open «Modifica simbolo» / «Edit symbol» on the pump. Use zoom, box, Ctrl+A, copy and paste, grid, magnet, turn
    and mirror, align, circle, polyline, outline, opacity, dashes and «vista esplosa» / «Exploded view». Open «Prova» /
    «Try» on `o_p6_anim`. Select the pump and open Parametri ▸ Simbolo / Parameters ▸ Symbol.
    Correct if: each tool does what it says. «Prova» / «Try» moves the level, the impeller and the signal. The gallery
    shows only the pumps, the changed tile with the ✎, and «Salva come…» / «Save as…» at the top. You check the tank
    and the valves of the gallery on `o_tank` and `o_valve` of `v_p2`.
26. **IDE** (second project) — the navigator `navigatore` of the frame
    Closes: Il navigatore di pagine.
    Open the frame and select the navigator `navigatore` (the footer). Push «+ Pulsante» / «+ Button», select the
    page `v_p6` and write the label `{{t0006}}`. Move the button, then push «×».
    Correct if: the button shows and opens `v_p6`. The label is translated in the two languages (en ↔ it). The
    position changes. «×» removes the button.
27. **web and LVGL** — `v_p5`: `p5_fp_pump2/cmd`, `p5_fp_pump3/cmd`
    Closes: La 2.25.1, the lock «🔒 Operator» / «🔒 Supervisor».
    Do checks 5 and 6 of `v_p5` without a login. Add an Operator user, as in step 3 of «Before you start». Log in with
    that user and look at the two pumps again.
    Correct if: without a login, there is «🔒 Operator» on `p5_fp_pump2/cmd` and «🔒 Supervisor» on
    `p5_fp_pump3/cmd`, on the web and on the panel. As Operator, the first lock goes away, and the second lock stays.
28. **IDE** (second project) — `p3_meter1`, the objects of `v_p3` linked to `p3_meter1.power` (`o_p3_leaf`,
    `o_p3_slider`)
    Closes: G-ter, i tag compositi nell'editor.
    In Configurazione ▸ Tag / Configuration ▸ Tags, use ✎ «Rinomina ovunque» / «Rename everywhere» on `p3_meter1`,
    for example to `p3_meter9`. Open `v_p3`. Try to write in the id field of a saved tag. Then push «+ Aggiungi
    variabile» / «+ Add variable» and write an id in the new row.
    Correct if: the references to the leaves in the synoptics follow the new name. The id field of a saved tag does
    not change, and its tooltip tells you to use ✎. The id field of the new row is writable.

**Not covered here.** These open items stay out of `v_p6`:

- Collaudo 2.28.0-dev.9, the part of the trend and of the report. In a trend of 24 h, a bucket is
  approximately 254 s, that is approximately 1 px: you cannot see a difference between the weighted mean and the
  simple mean. The page has no report.
- Collaudo 2.26.0-rc.15, the button with `on_press_fn`. Rule R7 of `check_templates.sh` forbids each
  button that calls a function.
- Collaudo 2.27.0-dev.3, the socket that refuses the writes to calculated tags. The check is a manual write
  on the socket, not an object.
- Collaudo 2.26.0-rc.15 and Il viewer leggero (the part of the window page). It needs one more
  file in `synoptics/`.
- Collaudo 2.26.0-rc.15: grid, radio, dark language selector, SVG logo, `faceplate_scale` and the veil in
  a window. The page has no space, and it needs a window page.
- Collaudo 2.26.0-rc.15: the LVGL drawing of grid, gauge, bell, language selector and recipes. These
  objects do not fit in the page.
- Collaudo 2.26.0-rc.15, the alarms in the language of the contents. The template has no alarms: the tool
  that assembled `project.yaml` from the pages does not merge the key `alarms`.
- Il navigatore di pagine, the groups of pages with `nav_links`. The groups of the validator use
  `page_tree` (see «Groups and navigators»), not `nav_links`.
- Importa SVG. It needs a symbol made from an SVG imported in the IDE.
- Il viewer leggero, the drag of grids and faceplates. The template has no `grid`.
- The Uncertain quality (the yellow dot). Scripts and calculated tags do not write that quality: without a device
  you cannot get it.
- The items of other subjects: AI assistant, updates and certificates, git and cloud, protocol sources, hardware and
  measurements through SSH, a plant in service. They are not checks to do on a page.

## Pending checks ▸ The «Test functions» button (v_p6, block G, 05-12-2026)

The 🧪 «Test functions» button of the viewer runs a project function by hand. Before 2.28.0-dev.27 it was on every
page of a project with a function, for every operator. Now it is off by default. A box in Configuration → Project → Project settings, section «Screen and access», turns
it on (`page_layout.show_function_tester`). The project has one function, `v_fn_bump`, that writes `fn.runs`.

1. **web** — every page, bottom left
   Open the viewer with the box off (as the template comes).
   Correct if: no 🧪 button on any page, also in the preview of the IDE.
2. **IDE** — Project settings, «Screen and access»
   Turn the box on. Deploy.
   Correct if: the 🧪 button is at the bottom left of every page of the viewer.
3. **web** — `c_p6_g`, `r_p6_fn_runs`
   Push 🧪, choose `v_fn_bump`, push «Run» two times.
   Correct if: «Runs» goes up by 1 at each run.
4. **IDE** — Project settings, «Screen and access»
   Turn the box off. Deploy.
   Correct if: the 🧪 button goes away; in `project.yaml` the key `show_function_tester` is not there.

## Communication ▸ Live values of a Modbus device (IDE, 05-12-2026)

The mappings of a Modbus device show a column «Valore» / «Value»: the value of each row, read every 2 s, before the
tags exist. Plan [`docs/plans/2026-12-05-valori-live-dei-dispositivi.md`](../../../docs/plans/2026-12-05-valori-live-dei-dispositivi.md).
The template has no Modbus source (rows with tags that do not exist make the validator of the project red): the checks
use a bus made by hand on a **copy** of the project, and a Modbus TCP simulator on the PC that runs the runtime (for
example `pymodbus`, port 5020, holding registers 0-9 with known values).

1. **IDE** — Communication → Protocols, a new Modbus TCP bus to 127.0.0.1:5020, a device with unit id 1, four rows:
   holding 0 `u16`, holding 1 `u16` scale 0.01, holding 2 bit 3, holding 500 `u16`. Do not save.
   Correct if: before the Save, the column «Value» shows the values of the simulator for the first three rows (the
   second with two decimals, the third `true` or `false`), and a red ✕ for the row at 500, with the reason in the
   tooltip. The values change within 2 s when they change in the simulator.
2. **IDE** — the same device
   Push «⏸ Stop reading». Change a value in the simulator.
   Correct if: the column stops (dashes), and the log of the simulator shows no more requests. «▶ Read live» starts
   again.
3. **IDE** — the same device, a long name
   Write a tag name of 40 characters in a row.
   Correct if: the column «Variable (tag ID)» grows and the whole name shows; the other columns get narrower.
4. **IDE in the cloud** — a project linked to a panel with a Modbus RTU bus that runs (for example a plant in service with
   tc620-magazzino, MCM260X-5AD)
   Open the device.
   Correct if: the column «Value» shows the values read by the panel; the bus of the panel keeps its round (no
   «port busy» in the log of the panel). Without a linked panel: «Not read: …» says to link one.

5. **IDE** — a copy of the project, a Modbus TCP or RTU bus, «+ From catalogue…» / «+ Dal catalogo…», a model with
   two groups or more (for example Pixsys MCM260X-5AD)
   Add it. Look at the tree of the Tags tab. Remove three rows with the ✕, and all the rows of one group. Save.
   Correct if: before the Save the card says «From the catalogue, not saved yet», and the Tags tab has no new variable
   and no new type. After the Save the variable exists, and its type has neither the three members removed nor the
   group with no rows. Remove the device before the Save instead: no type and no variable are left.

### The tag of a row (IDE, 09-12-2026)

Each row of the mappings has the description, the history, ⚙ (properties) and λ (expression) of its tag. The «Value»
column shows the tag, or a preview in italics before the tag exists. Use the same copy and the same simulator as above.

6. **IDE** — the device of check 1, the row at holding 0 with a tag that is saved and that the runtime sends
   Push ⚙. Set 1 decimal and the unit `bar`. Do not save.
   Correct if: the «Value» column shows the value of the tag in green, with 1 decimal and `bar`, at once. In the Tags
   tab the same tag has the same decimals and unit, and Save is on. After the Save the values stay the same.
7. **IDE** — the same device, a new row at holding 3 with a name that is not declared
   Push ⚙. Set the scale raw 0-27648 → eng 0-100. Write 13824 in the simulator.
   Correct if: the «Value» column shows `50` in italics (a preview), with the tooltip about the preview. After the
   Save the tag exists with the type `i16` (not `f64`), and the column shows `50` in normal type.
8. **IDE** — a device from the catalogue (check 5), a row of a leaf
   Push ⚙. Change the unit of the member.
   Correct if: the panel says that the change applies to all the variables of that type (when there are two or more).
   After the Save the type in the Types tab has the new unit. The history box of the row changes only that leaf
   (`member_history` of the variable). The row has no λ.
9. **IDE** — the row of check 6
   Push λ. Write an expression.
   Correct if: a warning says that the driver and the expression write the same value. The Tags tab shows the same
   warning under its λ.

### Pending checks ▸ Read the module and «Apply now» (IDE, 17-12-2026)

The section «Configurazione del modulo» / «Module configuration» of a device from the catalogue reads the module when
it opens, and «Applica ora» / «Apply now» writes the managed parameters of the draft to the module at once. Plan
[`docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md`](../../../docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md),
phases 1 and 2. The real module (Pixsys 2000.35.021 on RS-485) is a bench check: `docs/COLLAUDI_IN_SOSPESO.md`,
MS-1 to MS-6.

Use the same copy of the project and the same `pymodbus` simulator as above, with two changes:

- **A catalogue file of your own.** The 2000.35.021 of the product is RTU only, and «+ From catalogue…» does not offer
  it to a TCP bus. Copy `catalogo/dispositivi/pixsys/2000-35-021.json` and its `.jpg` to
  `<config>/catalogo-dispositivi/pixsys/` (`.run/config/…` with `start_runtime.sh`, `.run-editor/config/…` with
  `start_editor_develop.sh`). In the copy, change `"trasporto": "rtu"` to `"trasporto": "entrambi"`. The file with the
  same name wins, and the catalogue shows it as «yours».
- **A second unit in the simulator**, unit 2, with its own holding registers (not the ones of unit 1). Addresses
  0-13: `7, 34, 1, 1, 3, 0, 10, 2, 0, 0, 0, 0, 506, 50` (the values of the module on the bench). The simulator must
  accept writes (FC06). Unit 1 is the device of check 1: the IDE refuses a second device with the same unit id on a bus.

10. **IDE** — the Modbus TCP bus of check 1, «+ From catalogue…» / «+ Dal catalogo…», Pixsys 2000.35.021, unit 2. Do
    not save.
    Correct if: the section «Module configuration» shows four parameters, and under them «In the module: 1», «… 10»,
    «… 2» and «… 50». Address, baud, parity and the TV and TA ratios are not there. The card has no «Commissioning…»
    button: the bus is TCP.
11. **IDE** — the same device
    Set `filtro_dc` (holding 6) to 20. Do not save. Push «Apply now».
    Correct if: under the parameter «Written: from 10 to 20». The simulator has 20 at holding 6 of unit 2. The section reads the
    module again: «In the module: 20», no ≠. Push «Apply now» again: «Already the same, not written».
12. **IDE** — the same device
    Write 30 at holding 6 of unit 2 in the simulator. Push «Read again».
    Correct if: «In the module: 30» with a ≠. «Use the module values» shows; push it. The control shows 30, the ≠ goes
    away, and the button goes away. The three parameters still «— not managed —» stay not managed. After the Save,
    `project.yaml` has `valore: 30` in the `setup` of the device.
13. **IDE** — the same device
    Stop the simulator. Push «Apply now».
    Correct if: when the wait of the request ends, a red line «The setup was not written: …» with the reason. Nothing else
    changes. Start the simulator again.
14. **runtime log and audit** — after check 11
    Correct if: the log has «Modbus: apply the module setup now» with the user. The audit log (the System tab, or
    `GET /api/audit`) has a line `modbus.setup` with the user, the bus and `written: 1`.

### Pending checks ▸ The DIP drawing of the commissioning (IDE, 18-12-2026)

The window «Messa in servizio…» / «Commissioning…» draws the DIP switch bank in the position each mode needs, as the
product manual draws it: «ON» at the top left inside the bank, one slot per switch with the lever as a filled block
(top half = ON, bottom half = OFF), the numbers under the slots, the names of the module above. The catalogue gives
the positions (`dip`, `dip_dopo`, `dip_nomi`, `docs/HOWTO.md` §22). The step «after» comes only after a real write:
it is a bench check, `docs/COLLAUDI_IN_SOSPESO.md` MS-3b. No module and no serial port are needed for the checks
below: the window writes nothing before «Write and save».

15. **IDE** — a copy of the project, as Admin. A new Modbus RTU bus (any port, for example `/dev/ttyUSB9`, 9600 8N1),
    «+ From catalogue…» / «+ Dal catalogo…», Pixsys 2000.35.021, unit 2. Do not save. On the device card push
    «Commissioning…».
    Correct if: next to the modes `dip_1_0` and `dip_1_1` there is a DIP bank with «Addr» and «Baud» written
    vertically above it. `dip_1_0`: lever 1 at the top, lever 2 at the bottom. `dip_1_1`: both at the top. The mode
    «Current address and serial» has no drawing. The mouse on a bank shows «dip 1 (Addr) ON, dip 2 (Baud) OFF» (for
    `dip_1_0`).
16. **IDE** — the same window
    Choose `dip_1_1`, tick the confirmation, push «Next».
    Correct if: step 2 shows the instruction «Switch off the module, set the dips to 1-1 and switch it on again» and,
    under it, «Position of the dips:» with the bank, both levers at the top. Push «Cancel»: the window closes and
    writes nothing.
17. **IDE** — the same window, in the light theme and in the dark theme (the «Theme» button of the header)
    Correct if: the outline, the levers and the texts of the bank are in the colour of the text of the window, and
    read well on both backgrounds.

## Communication ▸ HTTP probe (v_p12, 09-12-2026)

The source `probe` (kind `http_probe`) sends an HTTP GET to two targets every 500 ms. Only an answer 200 is online.
Script functions `tags.quality(id)` and `tags.timestamp_ms(id)` are new in the same dev. Plan
[`docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md`](../../../docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md),
phase 1.

- Target A: `url: https://127.0.0.1:7443/health`, the panel itself. Its outputs are `p12.a_*`.
- Target B: the address in `p12.b_url` (`url_tag`), enabled by `p12.b_on` (`enabled_tag`). Its outputs are `p12.b_*`.
- The script `p12_probe_sim` moves target B through three steps of 10 s (`p12.step`): 0 = the panel itself, 1 =
  `https://127.0.0.1:1/` (a port with no server), 2 = disabled. It also writes `p12.b_quality` (from
  `tags.quality`) and `p12.b_age_s` (from `tags.timestamp_ms` of `p12.b_last_ok`).

A project made from a template does not start its sources until a person looks at them (Q58). Before the checks,
open Comunicazione → Protocolli / Communication → Protocols in the IDE, look at the card «HTTP PROBE», and push Save.

1. **web and LVGL** — `o_p12_a_online`, `r_p12_a_status`, `r_p12_a_ms`, `r_p12_a_last`
   Open the page «HTTP probe». Look at column A for 10 s.
   Correct if: the LED is green, the status is 200, the response time is a few ms (less than 100 on a panel), and
   «Last 200» shows the time of the panel and moves each second.
2. **web and LVGL** — column B, step 0
   Wait until «Step 0 of 0-2».
   Correct if: the URL ends with `:7443/health`, the two LEDs are green, the status is 200, and «Seconds since the
   last 200» is 0 or 1. Just after a start of the runtime, before the first 200, it shows -1.
3. **web and LVGL** — column B, step 1
   Wait until «Step 1 of 0-2».
   Correct if: the URL is `https://127.0.0.1:1/`. Within 1 s the LED «Online» is grey and the status is 0. «Last 200»
   stops. «Seconds since the last 200» goes up by 1 each second.
4. **web and LVGL** — column B, step 2
   Wait until «Step 2 of 0-2».
   Correct if: the LED «Enabled» is grey, the LED «Online» stays grey, and the status stays 0. «Seconds since the last
   200» goes on up to approximately 20. At the next step 0 it falls back to 0 or 1.
5. **web and LVGL** — `r_p12_b_quality`
   Correct if: «Quality of p12.b_status» shows `Good`.
6. **runtime log** — the panel, `journalctl --user -u sws-runtime` or `podman logs sws-runtime`
   Correct if: target 1 logs «HTTP probe: the target does not answer» once at each step 1, and «the target answers»
   once at each step 0. There is no line for each round.
7. **IDE** — a copy of the project, Communication → Protocols, the card «HTTP PROBE»
   Remove the URL of target A and leave the field «Address from tag» empty. Save.
   Correct if: the validator of the project gives a warning: the target has no address. Undo.

## Communication ▸ SSH command (v_p13, 09-12-2026)

The source `ssh` (kind `ssh_exec`) runs one command over SSH on each enabled target when its command tag `p13.run`
becomes true. Plan
[`docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md`](../../../docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md),
phase 2. The template carries no credentials: the source has port 1, where no server listens, and no password. So each
target fails, and the page shows the reason of each failure.

- Target A: `127.0.0.1`.
- Target B: `bad host`, an address with a space. ClearHMI refuses it before `ssh` starts.
- Target C: `127.0.0.1`, enabled by `p13.c_on` (`enabled_tag`). Without a value, C is skipped.

`p13.run` has `write_min_role: Supervisor`: log in as the Admin user of step 3 of «Before you start». As for
`v_p12`, open Communication → Protocols in the IDE and push Save before the checks.

1. **web and LVGL** — `o_p13_run`, `o_p13_run_led`, the rows A, B and C
   Push «Run the command».
   Correct if: within 2 s, A shows «exit 255: ssh: connect to host 127.0.0.1 port 1: Connection refused» and B
   shows «not a valid address: «bad host»». The two LEDs stay grey. C shows nothing. The LED «Running» is green for
   less than 1 s, then grey.
2. **web and LVGL** — `o_p13_c_on`
   Push «Target C on / off», then «Run the command».
   Correct if: C shows the same text as A. Push «Target C on / off» again and change nothing else: C keeps its text.
3. **web** — the anonymous user (Viewer), or an Operator
   Push «Run the command».
   Correct if: the write is refused. Nothing changes in the rows.
4. **runtime log**
   Correct if: each press gives one line «ssh: the command failed» for each failed target and one line «ssh: command
   done». The password never shows in the log, and `ps aux` on the panel shows no password while a command runs.
5. **IDE** — a copy of the project, a device with SSH (for example a panel), the card «SSH»
   Set port 22, the user and the password of the device, and the command `uptime`. Save. Push «Run the command».
   Correct if: A has a green LED and an empty text. The file `secrets.yaml` of the project has the password, and
   `project.yaml` has not.
6. **IDE** — the same copy
   Remove the role of `p13.run` in the Tags tab. Save.
   Correct if: the validator of the project warns that an Operator can write the command tag.

## Communication ▸ Modbus TCP address from a tag and reconnect wait (IDE, 09-12-2026)

Two fields of a Modbus TCP bus, for a test bench that changes the device or powers it off: «Indirizzo da tag» /
«Address from tag» (`host_tag`, a string tag) and «Attesa massima fra i tentativi (s)» / «Max reconnect wait (s)»
(`reconnect_max_s`, in AVANZATE / ADVANCED). The template has no Modbus source. The checks use a **copy** of the
project and two Modbus TCP simulators on the PC that runs the runtime (for example `pymodbus`), on 127.0.0.1:5020 and
127.0.0.2:5020, with a different value in holding register 0.

1. **IDE** — a new Modbus TCP bus, address 127.0.0.1, port 5020, one row: holding 0 `u16` to the tag `mb.value`. In
   «Address from tag», write `mb.host`. Save.
   Correct if: the Tags tab has `mb.host` of type `string`. `mb.value` shows the value of the first simulator.
2. **IDE or viewer** — write `127.0.0.2` to `mb.host`.
   Correct if: within 1 s `mb.value` shows the value of the second simulator. The log of the runtime has the line
   «address changed: «127.0.0.1» → «127.0.0.2»».
3. **IDE** — «Max reconnect wait (s)» = 2. Save. Stop the second simulator for 1 minute, then start it again.
   Correct if: `mb.value` comes back within 3 s after the start. Without the field (empty), it can take up to 30 s.

## Communication ▸ Expected absence (v_p38, web, LVGL, IDE and runtime log, 18-12-2026)

A Modbus source with an **expected absence** (`expected_absence`) is «at rest» while its condition holds: a bool tag,
or a daily time window. At rest the runtime polls as usual, but a silence is not an error: no WARN in the log, the
tags keep the last value as Uncertain, and the card shows a moon. `<source>.disponibile` tells the truth, and the
new tag `<source>.expected_absence` is true during the rest. Plan
[`docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`](../../../docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md),
phase P8. Manual: [`docs/manual/06_protocols.md`](../../../docs/manual/06_protocols.md), «Spegnere, tolleranza e
assenza prevista».

- The source `absent`: Modbus TCP to 127.0.0.1 port 1, where no server listens, so the connection is refused at each
  attempt. `reconnect_max_s: 2`. One register, holding 0, to `p38.value`. `expected_absence: {tag: p38.rest}`. The
  script `p38_sim` makes `p38.rest` true for 30 s and false for 30 s, and shows the seconds to the next change.
- The source `absent_always`: the same address, one register to `p38.always_value`, and
  `expected_absence: {tag: p38.always_true}`. `p38.always_true` is a derived tag with the expression `True`: a
  constant true tag is the way to say «always at rest» (decision 2 of the maintainer). The window `00:00`-`23:59` is
  not: `to` is excluded, so the source is not at rest at 23:59 of each day.
- The alarm `p38_comm` watches `absent.disponibile` (`bool_false`), with `inhibit_tag: absent.expected_absence` and
  **no** `on_delay_s`. The alarm that the IDE prepares has `on_delay_s: 60`: with a rest every 30 s that delay would
  start again from zero at each rest, and check 2 would never see the alarm.
- The window case is a check in the IDE, on a copy (check 6): a fixed window in the template would depend on the
  hour of the check. The pure rules of the window (midnight, the limits, `from` equal to `to`, the wrong times) are
  the tests `cargo test -p hmi-core daily_window`.

A project made from a template does not start its sources until a person looks at them (Q58). Before the checks,
open Comunicazione → Protocolli / Communication → Protocols in the IDE, look at the cards «absent» and
«absent_always», and push Save. Use an IDE and a runtime of `2.28.0-dev.53` or later.

1. **web and LVGL** — `o_p38_rest`, `o_p38_absence`, `o_p38_available`, `r_p38_quality`, `o_p38_viewer`
   Wait until the LED «p38.rest» comes on.
   Correct if: within 2 s the LED «absent.expected_absence» is on. The LED «absent.disponibile» stays off. «Quality of
   p38.value» says `Uncertain` within 4 s. «The source absent does not answer» is not in the list of active alarms:
   if it was active, it leaves the list at once, with no acknowledgement, and the last row of its history is
   «Suppressed» (the rule of `v_p37`).
2. **web and LVGL** — the same objects, `o_p38_hist`
   Wait until the LED «p38.rest» goes off.
   Correct if: within 2 s the LED «absent.expected_absence» goes off, and within 4 s «The source absent does not
   answer» is active, with a new row in its history. «Quality of p38.value» says `Bad` within 4 s. At the next rest
   the alarm leaves the list again (check 1).
3. **web and LVGL** — `o_p38_always_true`, `o_p38_always_absence`, `o_p38_always_available`, `r_p38_always_quality`
   Look at the right column for 1 minute.
   Correct if: the LEDs «p38.always_true» and «absent_always.expected_absence» are always on, and
   «absent_always.disponibile» is always off. «Quality of p38.always_value» says `Uncertain`, never `Bad`. Just after
   a start of the runtime it can say `Bad` for some seconds: the first attempt comes before the first round of the
   supervisor (every 2 s).
4. **runtime log** — the panel, `journalctl --user -u sws-runtime` or `podman logs sws-runtime`, for 3 minutes
   Correct if: while `p38.rest` is true there is no WARN and no INFO of the source `absent`, except at most one INFO
   «Modbus TCP: connessione» in its first 2 s (the supervisor sees the rest within 2 s). At each end of the rest
   there is **one** WARN «sessione caduta: connessione a 127.0.0.1:1: …», also when the same line came 1 minute
   before: it is the first fall after the rest. Out of the rest the INFO line «Modbus TCP: connessione» comes at each
   attempt (every 2 s): that is a source that is not at rest. The source `absent_always` writes no WARN and no INFO,
   except at most one «Modbus TCP: connessione» and one «sessione caduta» in the first 2 s after a start of the
   runtime.
5. **IDE** — Comunicazione → Protocolli / Communication → Protocols, the cards «absent» and «absent_always», and the
   dots of the sources in the tree
   Look at the card «absent» for 1 minute.
   Correct if: at rest the status shows a moon and «a riposo (assenza prevista)» / «at rest (expected absence)», in
   grey, with a text different from «non attiva» / «not active». Out of the rest the dot is red. The card
   «absent_always» always shows the moon. In the section DISPONIBILITÀ / AVAILABILITY, «Assenza prevista» /
   «Expected absence» shows «Quando un tag lo dice» / «When a tag says so» with the tag `p38.rest` (for «absent»)
   and `p38.always_true` (for «absent_always»).
6. **IDE** — a copy of the project, the card «absent_always», the window case
   In «Assenza prevista» / «Expected absence» choose «In una fascia oraria» / «In a daily time window». Write in
   «Dalle» / «From» the local time of the panel minus 10 minutes, and in «Alle» / «To» the time plus 10 minutes
   (for example `14:50` and `15:10` at 15:00). Save.
   Correct if: the card keeps the moon, and on the page `v_p38` the LED «absent_always.expected_absence» stays on.
   Then write in «Alle» / «To» the time minus 1 minute, and save. Correct if: within 2 s the moon goes away and the
   dot is red, the LED «absent_always.expected_absence» goes off, and «Quality of p38.always_value» says `Bad` within
   30 s. A window that passes midnight works too: for example `14:50` to `03:00` at 15:00 keeps the moon.
7. **IDE** — the same copy and card, the wrong times
   Write `25:00` in «Dalle» / «From».
   Correct if: under the window the card says «Un orario non è nella forma «HH:MM»…» / «A time is not in the form
   «HH:MM»…». At the Save the validator of the project gives a warning on
   `project.sources[absent_always].expected_absence.from`. Then write `00:00` and `23:59`: the card and the validator
   say that the window leaves out one minute a day, and suggest a constant true tag. Then write the same time in the
   two fields: the window never holds.
8. **IDE** — the same copy, the inhibition of the alarm
   In Allarmi / Alarms, remove the inhibit tag of `p38_comm`, and save.
   Correct if: the validator of the project gives a warning on `project.alarms[p38_comm].inhibit_tag`. In the card
   «absent», the section DISPONIBILITÀ / AVAILABILITY shows «Aggiungi l'inibizione» / «Add the inhibition». Push it:
   the Alarms tab opens with `inhibit_tag: absent.expected_absence` in the draft. Save: the warning goes away, and the
   button too.
9. **IDE** — the same copy, the alarm prepared by the IDE
   In the card «absent_always», push «Crea l'allarme di disponibilità» / «Create the availability alarm».
   Correct if: the draft of the alarm has the tag `absent_always.disponibile`, `on_delay_s: 60` and
   `inhibit_tag: absent_always.expected_absence`. Cancel, or delete the copy after the checks.

## Phone ▸ Operator on a phone (v_p14, 10-12-2026)

Under 600 px of width the web viewer puts the operator frame around the page of the integrator. Plan
[`docs/archive/2026-12-10-fase-2c-implementazione.md`](../../../docs/archive/2026-12-10-fase-2c-implementazione.md),
area 2. The LVGL viewer does not change.

Use a phone, or the device mode of the browser (F12, «Toggle device toolbar», 390 × 844). Open the viewer at
`https://<panel>:7443/`, then the page «Operator on a phone» (`v_p14`). The checks 1 to 9 are on the web viewer only.

1. **web, 390 px** — the frame
   Correct if: the header is 56 px high, with the plant name, «Page n of 23 · Operator on a phone», the chip «Online»
   with a green dot, and the bell. At the bottom there are four sections: Pages, Alarms, Trend, More. The page bar of
   the wide viewer is not there, and a swipe to the side does not change the page.
2. **web, 390 px** — the stage
   Push «100 %», then «Fit». Pinch with two fingers. Double tap on the gauge.
   Correct if: «Fit» shows the full width of the page; «100 %» shows the real pixels and scrolls with a finger. Two
   fingers zoom between 50 % and 400 %. A double tap zooms 2× on the point, and a second double tap goes back to
   «Fit». A tap on the page never sends a command: a tap on «Start» drawn in the page, short or held, opens its sheet
   when the finger lifts, with «Hold down», as in «In this page». A finger that scrolls opens nothing.
3. **web, 390 px** — «In this page»
   Correct if: the rows are Flow (l/s), Base pressure (bar), Inverter temperature (°C), then the commands Turbine run
   («Start…» and «Stop…»), Flow setpoint («Set…») and Mode («Set…»). The values are in Mono and move.
4. **web, 390 px** — `o_p14_start`
   Push «Start…». In the sheet, hold «Hold down» for 1 s and lift the finger. Then hold it until the bar is full.
   Correct if: the sheet shows «State now» Off and «After the command» On, and who commands. Lifting the finger at
   1 s empties the bar and sends nothing. When the bar is full (1.5 s), a green bar says «Command sent at HH:MM» and
   the LED of the page turns green.
5. **web, 390 px** — `o_p14_sp` and `o_p14_mode`
   Push «Set…» on Flow setpoint, write 40, hold. Push «Set…» on Mode, choose Auto, hold.
   Correct if: the setpoint of the page shows 40, and the radio of the page shows Auto. A value above 60 keeps
   «Hold down» off.
6. **web, 390 px** — the alarms
   Wait until the base pressure goes above 25 bar.
   Correct if: the row Base pressure has a red square with «1» on the left. The bell shows 1. The section Alarms shows
   «Base pressure high», title bold, «Active, to acknowledge», and «Acknowledge». After «Acknowledge» the square has
   only the outline. When the pressure falls (the ramp starts again at 20), the row is dashed: «Back to normal at
   HH:MM, to acknowledge». Nothing blinks. The temperature alarm has an amber diamond with «2».
7. **web, 390 px** — the section Trend
   Correct if: the chips are Flow and Base pressure. The ranges 1 h, 8 h, 24 h and 7 d change the chart.
8. **web, 390 px** — the connection
   Stop the runtime on the panel for 30 s (`systemctl --user stop sws-runtime`), then start it again.
   Correct if: after about 5 s the chip says «Reconnecting…» with an amber dot, and each value has «at HH:MM» under
   it. From 10 s the chip says «Not connected» with an empty red circle; the red banner says «Connection lost at
   HH:MM» and has «Try again now»; the stage is grey with «Values stopped at HH:MM»; the values show «—» with «last …
   at HH:MM»; the commands are dashed and off. An open sheet closes. When the runtime answers, a green banner says
   «Online again at HH:MM» for 3 s.
9. **web, a phone turned** — landscape, height under 500 px
   Correct if: the page fills the screen, and the header is one row of 32 px with the page name, «In this page», the
   chip of the connection and the bell. «In this page» opens a panel from the right with the values and the commands;
   a command still asks for «Hold down». The bell opens the alarms in the same panel; ✕ closes it.
   On Chrome for Android, in portrait, push «⤢ Turn»: the viewer goes to the full screen, locked in landscape, and the
   header has «⤡ Upright», which goes back. On an iPhone «Turn» is not there.
10. **web, 390 px, a user without the role** — `v_p5`, the command of `p5_pump3`
    Correct if: the row shows «Needs the role Supervisor» in place of the button, and a push opens the sign-in.
11. **IDE** — a copy of the project: add a page with the format «Telefono (390×844)», tick «Page for phone» in the
    page properties (Navigation), add one object, and deploy.
    Correct if: under 600 px the viewer opens only that page, fitted to the width, without the frame. At 1280 px the
    viewer shows every page as before. The copy is not a template: the rules R1 and R6 do not allow a phone page here.

## Phone ▸ Remote link (v_p39, phone, cloud, web viewer, LVGL and audit, 18-12-2026)

The page that the link of the remote screen opens. It shows who is signed in (`r_p39_user`, `r_p39_role`), and it has
three commands: `o_p39_pump` on `p39.pump` (threshold Operator), `o_p39_oven` on `p39.oven` (threshold Admin) and
`o_p39_critical` on `p39.critical` (critical, with a reason). Plan
[`docs/plans/2026-12-17-link-remoto-al-sinottico.md`](../../../docs/plans/2026-12-17-link-remoto-al-sinottico.md),
phase L6: one page for the checks of phases L1-L4. The «Security ▸» sections below give the details of each phase.
Manual: [chapter 09](../../../docs/manual/09_auth_rbac.md), «Accesso da fuori la rete del pannello», and
[chapter 18](../../../docs/manual/18_container_e_comunicazione.md), «Il link dello schermo».

You need:

- the test panel, paired with the code to a cloud company, with this project deployed;
- the users `op_lan` (no «Remote access») and `op_remote` (with «Remote access») of «Before you start», step 3;
- two cloud accounts of the company: one Amministratore / Administrator and one Sviluppatore / Developer;
- a PC of the panel's LAN, and a phone on mobile data (Wi-Fi off);
- for step 3 only: a way to reach the panel's port 7443 from outside, for example a VPN on another subnet.

⚠ Do not do these checks on a plant in service, and do not open a port of a real plant to the Internet for them.

1. **web viewer** — the PC of the LAN, `https://<panel>:7443/#pagina=v_p39`
   Correct if: the page «Remote link» opens with no login, not the home page. «Signed in as:» and «Role:» have no
   value. A push on «Pump» asks for the sign-in.
2. **web viewer** — the same PC
   Sign in as `op_lan`. Push «Pump», then «Oven».
   Correct if: «Signed in as: op_lan» and «Role: Operator». «Pump» writes: its LED changes. «Oven» opens the
   sign-in again: an Operator is not enough, and the viewer sends no write. In the panel's network «Remote access»
   does not count.
3. **web viewer** — from outside, `https://<address of the panel from outside>:7443/#pagina=v_p39`
   Correct if: the sign-in screen shows at once, with «You are outside the panel's network…» and no «Cancel». No
   value of the page shows. `op_lan` is refused with «This user has no remote access…». `op_remote` gets in, on the
   page «Remote link», with «Signed in as: op_remote». «Pump» writes.
4. **phone** — no cloud session, `https://<gateway>/open/<panel>#pagina=v_p39`
   Sign in as the Sviluppatore / Developer.
   Correct if: the screen opens in the same tab, on «Remote link». «Signed in as: cloud:<email>», «Role: Operator».
   «Pump» writes; «Oven» opens the sign-in: the viewer does not send a write that the role does not allow. The panel's
   `audit.jsonl` has `tag.write` of `p39.pump` with actor `cloud:<email>`.
5. **phone** — a new private window, the same link
   Sign in as the Amministratore / Administrator.
   Correct if: «Role: Admin», and «Oven» writes.
6. **phone** — the screen of step 4 (the Sviluppatore)
   Push «Critical».
   Correct if: the confirmation and the reason are asked, the password is not. The audit row of `p39.critical` has the
   reason. Then sign in, in the same screen, as `op_remote`, and push «Critical» again: the password and the reason
   are asked. «Signed in as:» shows `op_remote`.
7. **phone** — a new private window, the same link, then «Entra con un utente del pannello» / «Sign in with a user of
   the panel»
   Sign in as `op_lan`, then as `op_remote`.
   Correct if: `op_lan` is refused with «Pannello non raggiungibile o credenziali errate.» / «Panel not reachable or
   wrong credentials.»: before the cloud login every refusal has this one text (decision 13 of 18-12-2026, phase D7).
   `op_remote` opens the screen on «Remote link», with «Signed in as: op_remote». The «More» / «Altro» tab of the
   phone says «Accesso come op_remote (Operator)» / «Signed in as op_remote (Operator)», with «Esci» / «Sign out»,
   not «Senza accesso» / «Not signed in» (phase D7).
8. **cloud IDE** — the project open, connected to the test panel, the page `v_p39` open in the editor
   Click «Copia link» / «Copy link» next to «Viewer». Scan the QR with the phone.
   Correct if: the link in clear is `https://<gateway>/open/<panel>#pagina=v_p39`, and the phone opens it as in step 4.
9. **LVGL** — the panel's own screen, the page «Remote link»
   Correct if: the page shows as on the web, and nothing asks for a login: the panel's screen talks to the runtime
   on `127.0.0.1`, which is inside. «Signed in as:» is empty until somebody signs in on the panel.

Two limits, written in the manual (chapter 09, §3): an LVGL viewer on **another** device, outside the panel's
networks, has no login and is refused. A reverse proxy in the LAN in front of the panel makes every request look
inside.

## Charts ▸ Trend (v_p15, phases T1-T3, 11-12-2026)

The values window of the trend stays open after a tap or a drag. Plan
[`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md), phase T1.
The web and the LVGL panel use the same gestures: 8 px for a drag, 500 ms for a hold, 10 px around the line for a tap
on it. The tags `p15.wave` (triangle, 0 to 100 %, 120 s) and `p15.level` (ramp, 10 to 30 m, 300 s) move by themselves
and have history.

After the deploy, wait 2 minutes. Then reload the page (on the panel, go to a different page and come back). Do the
checks on `o_p15_trend` (10 min, raw samples), then again on `o_p15_trend_small` (1 h, buckets, the size of the trends of
a page «Energy»).

1. **web (finger) and LVGL** — `o_p15_trend`
   Tap the middle of the plot, then lift the finger.
   Correct if: a solid grey line (`#94a3b8`) and the values window stay at that point after the finger lifts. The
   window shows the time and the two values. When new samples come in, the line moves to the left with its instant.
2. **web (finger) and LVGL** — `o_p15_trend`, the window of check 1
   Tap 100 px to the left of the line. Then tap about 20 px from the line.
   Correct if: the first tap moves the window to the new point. The second tap closes it: for a finger, the line
   takes the taps within the side of the buttons (39 px here, 28 px on the small trend). With the mouse, a click
   20 px from the line moves the window: the mouse keeps 10 px.
3. **web (finger) and LVGL** — `o_p15_trend`
   Drag the finger along the plot, then lift it.
   Correct if: during the drag a dashed line follows the finger and reads the values; there is no zoom box. When the
   finger lifts, the window stays at that point, with a solid line.
4. **web (finger) and LVGL** — `o_p15_trend`, with a window stopped
   Hold the finger still for 0.5 s on a different point, then drag 200 px.
   Correct if: a zoom box shows, and the stopped window stays where it was. The box is as tall as the plot while the
   finger stays within a quarter of the plot height: a finger that is not perfectly horizontal still makes a zoom in
   time only. When the finger lifts, the trend zooms on the box. If the stopped instant is outside the zoom, the window is not shown. After ⟲ it shows again, if its
   instant is still in the time window of the trend.
5. **web (mouse)** — `o_p15_trend`
   Move the mouse on the plot. Click once. Move the mouse again. Then drag with the mouse.
   Correct if: before the click the mouse reads the values with a dashed line. The click stops the window as a tap
   does, and after the click the mouse no longer moves it. The drag makes a zoom box, as before.
6. **web and LVGL** — `o_p15_trend`, the legend
   Tap «Wave» in the legend, then tap it again.
   Correct if: the tap hides and shows the line of «Wave», and it does not stop or move the window.
7. **web and LVGL** — `o_p15_trend_small`
   Do the checks 1 to 4 again on the small trend.
   Correct if: the results are the same. A tap on the small plot is never taken for a drag.
8. **web** — `o_p15_trend`, ⤢ (expanded view)
   Open the expanded view and tap the plot two times.
   Correct if: the first tap puts the marker M1 with the values window at its time. The second tap puts M2, and the
   window goes: the table of the measures is under the chart (phase T4). The checks of the markers are in
   «Charts ▸ Trend markers» (`v_p16`).

The checks 9 to 12 are for phase T2: the zooms, ↶, ⟲ and the pan. With a finger, a zoom is «hold 0.5 s, then drag».
With the mouse, the first zoom is a drag, and a zoom inside a zoom is Shift+drag.

9. **web and LVGL** — `o_p15_trend`, two zooms and two ↶
   Make a zoom on the middle half of the plot. Then make a second zoom inside it. Push ↶, then ↶ again.
   Correct if: after the first zoom, ↶ and ⟲ show at the top right, and ◀/▶ go away. The second zoom shows a part of
   the first. The first ↶ shows the first zoom again. The second ↶ shows the live window, and ↶ and ⟲ go away.
10. **web and LVGL** — `o_p15_trend`, the pan in a zoom
   Make a zoom on the left half. Drag the plot to the left, then to the right. Then drag to the left 5 times.
   Correct if: during the drag the lines follow the finger (on LVGL the numbers of the axes move only at the release).
   At the release, the data of the new range come in. The drags to the left stop when the right edge is now: the time
   axis ends at the time of the clock, and one more drag does not move it.
11. **web and LVGL** — `o_p15_trend`, ◀ ◀, zoom, ⟲
   Push ◀ two times. Then make a zoom. Then push ⟲.
   Correct if: after ◀, ⟲ shows too (new). During the zoom ◀/▶ are not there. ⟲ goes back to the live window: no
   «-Nm» label, ◀/▶ are back, and the line moves with the time again.
12. **web** — `o_p15_trend`, ⤢ (expanded view)
   Choose «1h». Wait 10 s. Push ◀ in the toolbar, then make a zoom, then push ⟲.
   Correct if: in «1h» the line moves with the time (before, a preset loaded the data once). ◀ moves the window back.
   The zoom shows «Selection». ⟲ goes back to «1h» in live. After «all», ⟲ goes back to «Live».

Check 13 is for the fix after the collaudo of the dev.42 (11-12-2026): the buttons were too small for a finger.

13. **web and LVGL** — `o_p15_trend` and `o_p15_trend_small`, the buttons
   Make a zoom on each trend. Look at ↶, ⟲, ⬇ CSV (web only), ⤢ at the top right, and ◀/▶ at the bottom before
   the zoom. Then, in the IDE, set «Buttons (% of the shorter side)» of `o_p15_trend_small` to 20 and deploy.
   Correct if: the buttons are squares of 39 px on `o_p15_trend` (10 % of 390) and of 28 px on `o_p15_trend_small`
   (the minimum). ⤢ is the last button of the row, at the right, and does not cover «⬇ CSV». With 20 % the
   buttons of the small trend are 38 px. The icons grow with the buttons.

The checks 14 and 15 are for phase T3 (12-12-2026): the units in the readings, and the measures on the server. The
measures show in the trend in phase T4 (web) and T5 (LVGL); here the route.

14. **web and LVGL** — `o_p15_trend` and `o_p15_trend_one`, the units in the readings
   Tap the middle of `o_p15_trend`. Then look at `o_p15_trend_one` without a tap.
   Correct if: the window shows «Wave: 45.3 %» and «Level: 21.40 m»: the decimals and the unit of each tag (1 and
   «%» for `p15.wave`, 2 and «m» for `p15.level`). The trend with one line shows its value at the top right as
   «21.40 m». The numbers of the Y axis stay as before, without the unit.
15. **gateway or panel** — the route of the measures
   Open in the browser, signed in, `/api/history/measures?tags=p15.wave,p15.level&from_ms=<now − 10 min>&to_ms=<now>`
   (the times in ms, for example from `Date.now()` in the console of the browser).
   Correct if: the answer has `measures` with two entries. For `p15.wave`, `mean` is near 50, `min` and `max` are
   near 0 and 100 (a triangle of 120 s), and `integral_h` is near 8.3 (50 % for 1/6 h). For `p15.level`,
   `slope_per_h` is `delta` × 6 (10 min are 1/6 h). Ask again with `from_ms` = now − 60 s: `slope_per_h` is near 240
   (20 m in 300 s), or negative if the ramp started again inside that minute. A runtime older than T3 answers `[]`.

16. **web and LVGL** — `o_p15_trend`, `o_p15_trend_small` and `o_p15_trend_one`, the row of buttons
   Look at the top right of each trend.
   Correct if: the plot starts under the row of buttons. «⬇ CSV» (web) and ⤢ do not cover the top number of the
   axis or the current value. With more than one line, the legend is in the row of the buttons, on the left. Plan
   [`docs/plans/2026-12-13-quattro-semi-in-una-sessione.md`](../../../docs/plans/2026-12-13-quattro-semi-in-una-sessione.md),
   part 1.

## Charts ▸ Trend markers (v_p16, phases T4 and T5, 12-12-2026 and 13-12-2026)

The measure markers of the expanded view: on the web (phase T4) and at full screen on the LVGL panel (phase T5). Plan
[`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md). The server computes the measures from the samples between the two
markers (`GET /api/history/measures`, phase T3). The three tags move by themselves and have history:

- `p16.power` — always 1200 W: the integral is 20 Wh for each minute between the markers;
- `p16.pump` — on for 5 min, off for 5 min (computed from `p16.pump_wave`): 50 % on and 2 switches in 10 min;
- `p16.flow` — a triangle from 0 to 12 m³/h, period 10 min: over 10 min the mean is 6 m³/h and the integral 1 m³.

`o_p16_trend` shows 30 min and has `trend_max_markers: 3`. After the deploy, wait 12 minutes for the checks 1 to 5,
and 32 minutes for check 6.

1. **web** — `o_p16_trend`, ⤢ (expanded view)
   Open the expanded view. Look at the bar under the chart. Then look at the toolbar.
   Correct if: the bar says «Tap the chart: one marker shows the values, two show the measures (at most 3). A tap on
   a marker removes it.» The button ✛ of the old cursors A/B is not in the toolbar. The toolbar has no button for
   each trace: the legend is on the chart.
2. **web** — the expanded view, two markers 10 min apart
   Tap the plot at a point. Then tap a second point a third of the plot width to the left (10 min).
   Correct if: two dashed amber lines show, with the labels «M1» and «M2» at the top. The interval between them is
   shaded. The values window does not show. The bar shows «from M1» and «to M2» and «M2 → M1 · Δt 10m» (about): the
   measures always go from the earlier marker to the later one. The table has one row for each trace:
   - Power: 1200 W at M2 and at M1, Δ +0 W, min, max and mean 1200 W, integral about 200 Wh (20 Wh for each minute
     of Δt), slope +0 W/h;
   - Pump: 0 or 1 at the two markers, «—» in the numeric columns, «On» about 5m (50 %), «Switches» 2 (1 or 3 when a
     marker is very near a switch);
   - Flow: min about 0.0 and max about 12.0 m³/h, mean about 6.0 m³/h, integral about 1.00 m³.
3. **web** — the expanded view, a third and a fourth marker
   Tap a third point. Then tap a fourth point.
   Correct if: after the third tap, M1, M2 and M3 are all there (the maximum is 3), and the pair is M2 → M3, the last
   two. After the fourth tap, M1 goes away: the menus list M2, M3 and M4. Only the two markers of the pair are amber;
   the other is grey.
4. **web** — the expanded view, «from» and «to»
   In «from», select the grey marker. Then select in «to» the same marker as in «from».
   Correct if: the first choice changes the shaded interval and the table: the measures go from the earlier of the
   two markers to the later one. With the same marker twice, the bar says «Select two markers at different times» and
   the table goes away.
5. **web** — the expanded view, a tap on a marker, «Clear markers», a hidden trace
   Tap on a marker line. Then push «Clear markers». Then tap two points again. Then tap «Pump» in the legend of the chart.
   Correct if: the tap on a line removes that marker. «Clear markers» removes all of them, and the next two markers
   are M1 and M2 again. With «Pump» hidden, its row and the columns «On» and «Switches» go away, and the other rows
   stay the same.
6. **web** — the expanded view, 30 min (after 32 minutes of history)
   Clear the markers. Tap near the left edge of the plot and near the right edge, 30 min apart.
   Correct if: Power gives about 600 Wh, Pump about 15m (50 %) and 6 switches, Flow about 3.00 m³.
7. **IDE** — the panel of properties of `o_p16_trend`, on a copy of the template
   Look at the section «Scale», at the bottom. Set «Maximum markers» to 9. Open the expanded view and tap 7 times.
   Correct if: the sub-section «Measure markers» shows «Maximum markers» with 3. With 9, 6 markers stay: the view
   keeps the field between 2 and 6. An empty field gives 2.

The checks 8 to 11 are for phase T5, on the LVGL panel. The panel has no menus: «from» and «to» are buttons, and each
tap goes to the next marker. The band of the measures comes with the first marker; on a narrow screen the table drops
columns: first «Slope», then the values at the two markers, then «Min» and «Max».

8. **LVGL** — `o_p16_trend`, ⤢ (full screen)
   Push ⤢. Look at the top of the plot. Tap the plot at a point.
   Correct if: before the tap, one small line at the top of the plot says «Tap the chart: one marker shows the
   values, two show the measures (at most 3). A tap on a marker removes it.», and the plot has the height of before.
   After the tap, a dashed line «M1» shows with the values window at its time, and a band comes under the time
   labels: «Markers», the same help and «Clear markers» on the right. The plot gets shorter. With the second marker
   the values window goes.
9. **LVGL** — full screen, two markers 10 min apart
   Tap a second point a third of the plot width to the left (10 min).
   Correct if: the band shows «from M1 · hh:mm:ss», «to M2 · hh:mm:ss» and «M2 → M1 · Δt 10m» (about). First the
   note «Calculating the measures…», then the table. The numbers are those of the web for the same two markers
   (check 2): about 200 Wh, 5m (50 %) and 2 switches, 1.00 m³ and mean 6.0 m³/h.
10. **LVGL** — full screen, «from», «to», a tap on a marker, «Clear markers»
   Tap a third point. Push «from» two times. Then push «to» until it names the same marker as «from». Then tap on a
   marker line. Then push «Clear markers».
   Correct if: «from» goes to the next marker at each tap, and the shaded interval and the table follow it. With the
   same marker twice, the band says «Select two markers at different times.». The tap on a line removes that marker.
   «Clear markers» removes all of them, and the band goes away.
11. **LVGL** — full screen, back to the box
   Put two markers. Push ⤢ again.
   Correct if: the trend goes back to its box without markers and without the band. A tap on the plot in the box
   shows the values window, as before.

## Charts ▸ Bar chart (v_p17, phase B1, 12-12-2026)

One layout for the bar chart on the web and on the LVGL panel. Plan
[`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md), phase B1.
The positions come from one function, written twice (`hmi-core/src/bar_layout.rs` and
`editor/src/canvas/barChart/barLayout.ts`) and tested on the same cases (`tests/fixtures/bar-layout.json`). The
bands that hold text follow `font_size`: 18 + font under the columns, 25 + (font − 1) for the ticks, (font − 1) + 4
for a row of the legend. With the font 10 they are the numbers of before: 28, 34 and 13. The six tags move by
themselves.

1. **web and LVGL** — `o_p17_font10` and `o_p17_font14`
   Look at the two charts in the browser, then on the panel.
   Correct if: on each engine the plot of `o_p17_font10` starts at 48 px from the left edge (14 for the title «%»,
   34 for the ticks) and ends 58 px above the bottom edge (28 for the names, 30 for two rows of legend). On
   `o_p17_font14` the plot starts at 56 px (18 + 38) and ends 70 px above the bottom edge: the names, the ticks and the
   legend are larger, the rows of the legend do not overlap, and the title «%» stays in the middle of the plot, on the
   left of the tick numbers (phase B2: the title has its own band). The two engines put bars, names, ticks, the dashed line at 80
   and the legend at the same places, within 1 px.
2. **web and LVGL** — `o_p17_stacked`
   Look at the chart for 1 minute.
   Correct if: there is one bar of three segments, from the bottom: Tank A, Tank B, Tank C, with the colours of the
   legend. The scale goes from 0 to 300 with the ticks 0, 100, 200, 300. A segment shows its value only when the
   value fits in it (phase B2: the height of the font + 2 px, and the width of the text + 4 px).
3. **web and LVGL** — `o_p17_horizontal`
   Look at the chart for 2 minutes.
   Correct if: each series has its own scale, so there are no ticks and no zero line. When Grid or Battery goes
   below zero, its bar starts at the zero of its own scale (the middle of the plot) and goes to the left, with the
   value on its left. The names are on the left, at the font 12.

## Charts ▸ Bar chart texts (v_p18, phase B2, 12-12-2026)

A text of the bar chart is never cut: it fits, it ends with «…», or it is not drawn. A number is never shortened. Plan
[`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md), phase B2.
The shared layout (`bar_layout.rs`, `barLayout.ts`) gets the width of the texts from the engine: the browser measures
with its font, the panel with the font of LVGL. A name can thus end at a different letter on the two engines. The
tags are constant, except `p18.sweep`, which goes from 0 to 100 % and back every 60 s.

1. **web and LVGL** — `o_p18_names`
   Look at the chart for 1 minute.
   Correct if: the names that are wider than their column end with «…» («Battery storage», «Proxmox server»), and no
   name touches the next one. «Photovoltaic» (always 100 %) has its value over the bar, in the band above the plot,
   not on the bar. «Grid» (always −5 % on a scale from 0) has no bar, and «-5%» stands on the zero line. The title «%»
   is on the left of the tick numbers and does not touch them. Two dashed amber lines at 20 and 80.
2. **web and LVGL** — `o_p18_font20`
   Look at the chart for 1 minute.
   Correct if: «100%» of Tank A is inside the end of its bar, in a dark colour: over the bar there is no room at the
   font 20. The value of Tank B is over its bar, and goes inside the end of the bar near 100 %. The title «Level of the
   two tanks (%)» is longer than the plot: it ends with «…».
3. **web and LVGL** — `o_p18_narrow`
   Look at the ten columns.
   Correct if: the odd columns (always 1234.5 W) show no value: «1234.5 W» is wider than the column (40 px), and it
   is not shortened. The even columns show «12.5 W» over their short bars. The names 1 to 10 are whole.
4. **web and LVGL** — `o_p18_horizontal`
   Look at the chart for 1 minute.
   Correct if: the names column takes at most 144 px (40 % of 360), and «Photovoltaic inverter on the roof» ends with
   «…». The tick numbers 0, 25, 50, 75 and 100 are under the plot, inside the frame; «100» ends at the right edge. The
   full bar shows «100%» inside its end. «House» (−5 %) has no bar, and «-5%» stands on the right of the zero.
5. **web and LVGL** — `o_p18_legend`
   Look at the legend.
   Correct if: the legend has 5 rows of two columns: 9 names, then «+3» in the last cell. It takes at most 35 % of the
   height (80 px of 230): the bars keep the rest. The bars of the three series that have no entry are still drawn.
6. **IDE** — the properties panel of a bar chart
   Select `o_p18_names`. Open the sections «States» and «Text».
   Correct if: «States» has four thresholds: Warn Low 20, Warn High 80, Alarm Low and Alarm High empty. In «Text» the
   boxes «Values», «Labels» and «Thresholds» are on, «Legend» is off: the boxes show what the chart draws. Add a new
   bar chart from the palette: it has no `min` and no `max` (the YAML of the page shows neither).

## Charts ▸ Bar chart scale and grid (v_p19, phase B3, 12-12-2026)

One scale for all the bars, and the grid. Plan
[`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md), phase B3.
With `bar_scale: shared` the object `min`/`max` stay exact; without them the scale is the union of the series (a series
without `min`/`max` counts as 0..100); without `min`/`max` in the series, the values. The ends that come from the
series or the values are rounded. The ticks go only on round numbers (1, 2, 2.5 or 5 × 10ⁿ). Without `bar_ticks` there
is about one tick every four lines of text (40 px at the font 10), from 3 to 11. The shared layout gives the same
ticks on the two engines (cases in `tests/fixtures/bar-layout.json` and `tests/fixtures/nice-ticks.json`). The tags
are constant, except `p19.house`, `p19.grid` and `p19.c`, which move by themselves.

1. **web and LVGL** — `o_p19_per_series` and `o_p19_shared`
   Look at the two charts for 1 minute.
   Correct if: `o_p19_per_series` (the default, each series has its own scale) has no tick numbers, no grid and no
   zero line. `o_p19_shared` has the same four series on one axis: the numbers -10000, -5000, 0, 5000 and 10000 on the
   left, a grid line at each number, and the zero line in the middle. «Grid» and «Battery» go down from the zero
   line when they are negative. «Server» (180 W) is a very short bar.
2. **web and LVGL** — `o_p19_exact`
   Look at the chart.
   Correct if: the numbers are 0, 50 and 100. The top of the plot is 130 and has no number: `min` and `max` of the
   object stay exact, and the ticks go only on the round numbers inside them. «Tank C» moves from 0 to 100.
3. **web and LVGL** — `o_p19_lines`
   Look at the chart.
   Correct if: the numbers are 0, 25, 50, 75 and 100, with a solid grid line at each. The axis lines are drawn over
   the grid.
4. **web and LVGL** — `o_p19_dashed`
   Look at the chart.
   Correct if: the grid lines are dashed, 2 px wide, in a light grey (`grid_color: #475569`). Between two numbers
   there is one thinner-looking line at 50 % (a marked line every 2: at 12.5, 37.5, 62.5 and 87.5). The numbers are
   light blue (`axis_color: #38bdf8`). The axis lines keep their colour.
5. **web and LVGL** — `o_p19_dots`
   Look at the chart.
   Correct if: the bars are horizontal, the numbers 0, 20, 40, 60, 80 and 100 are under the plot, and the grid lines
   are dotted. Between two numbers there are four lines at 50 % (a marked line every 5).
6. **web and LVGL** — `o_p19_none`
   Look at the chart.
   Correct if: the numbers -50, 0, 50 and 100 are on the left, but there is no grid and no zero line. «Tank B»
   (always −20 %) goes down from the zero, with no line under it.
7. **IDE** — the properties panel of a bar chart
   Select `o_p19_per_series`, then `o_p19_shared`. Open the sections «Scale», «Colours» and «Style».
   Correct if: with `o_p19_per_series`, «Scale» says «Per series», has no Min and Max of the object, and the grid
   block in «Style» is grey with a text that says why. With `o_p19_shared`, «Scale» says «Shared», has Min and Max of
   the object (empty) and «Numbered ticks» shows «auto». The grid block is active: Style «Lines», Width 1, Marked line
   every 1, Zero line on. «Colours» has «Color of the numbers» and «Grid color». Change the scale to «Per series»:
   the file loses `bar_scale`.

## Charts ▸ Bar chart angles (v_p20, phase B4, 12-12-2026)

The names under the columns turned by 45° or 90° (`bar_label_angle`), and the values turned by 90°
(`bar_values_vertical`). Plan [`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md),
phase B4. Vertical charts only: a horizontal chart ignores the two fields. The names of a stacked chart are in the
legend, so `bar_label_angle` does not apply there. A turned text turns around its centre, counterclockwise. A text is
never cut: it fits, it ends with «…», or it is not drawn. The band of the turned names grows with the longest name, up
to 40 % of the height. The shared layout gives the same texts on the two engines (cases «B4: …» in
`tests/fixtures/bar-layout.json`); the font of each engine can change by one or two letters where a name ends with «…».
The tags are constant, except `p20.a` (from 0 to 100 % and back every 60 s).

1. **web and LVGL** — `o_p20_names45`
   Look at the chart.
   Correct if: the 12 names go down to the left at 45°, and each name ends under its column. The band under the axis
   is taller than with straight names. The first name, «Photovoltaic roof», is shortened with «…»: it would go out of
   the frame on the left. The last name, «Swimming pool filter and heater», ends with «…»: it is longer than the band.
   No name touches the frame.
2. **web and LVGL** — `o_p20_names90`
   Look at the chart.
   Correct if: the 12 names read from the bottom to the top, centred under their columns. The band stops at 40 % of
   the height (108 px of 270): «Photovoltaic roof» fits, «Swimming pool filter and heater» ends with «…». The frame of
   the chart is one rectangle: on LVGL, nothing repeats on the right of it.
3. **web and LVGL** — `o_p20_values`
   Look at the chart.
   Correct if: the values read from the bottom to the top. «4.0 %» is over the low bar. «100.0 %» is inside the tip of
   the full bar, in a dark colour. «-15.0 %» is under the negative bar. «0.0 %» is over the zero line. «Sweep» moves
   from 0 to 100 %: its value goes over the bar, and inside the tip when the bar is near the top. The names under the
   columns stay straight.
4. **web and LVGL** — `o_p20_stacked`
   Look at the chart.
   Correct if: one bar with three segments. «1200 W» and «2500 W» read from the bottom to the top, in the middle of
   their segments. The «Server» segment (300 W) is too short for its value and has no text. The legend under the bar
   gives the three names.
5. **web and LVGL** — `o_p20_horizontal`
   Look at the chart.
   Correct if: the bars are horizontal and all the texts are straight: the names on the left, the values after the
   end of the bars, the numbers 0 to 100 under the plot. The two fields of the object (90° and values turned) change
   nothing.
6. **IDE** — the properties panel of a bar chart
   Select `o_p20_names45`, then `o_p20_stacked`, then `o_p20_horizontal`. Open the section «Text».
   Correct if: with `o_p20_names45`, «Angle of the names» shows 45° and «Vertical values» is off. With
   `o_p20_stacked`, the angle is grey, with a text that says why (stacked bars have no names under the columns), and
   «Vertical values» is on. With `o_p20_horizontal`, both are grey, with a text that says they work only with vertical
   bars. Set the angle of `o_p20_names45` to 0°: the file loses `bar_label_angle`. Clear «Vertical values» of
   `o_p20_values`: the file loses `bar_values_vertical`.

## Charts ▸ Bar chart legend (v_p21, phase B5, 12-12-2026)

The legend of the bar chart: where it is (`bar_legend_position`: under the chart, over it, at its right), how it fills
(`bar_legend_order`: in rows or in columns), how many columns (`bar_legend_columns`: absent = 2 under and over, 1 at
the right; 0 = as many as fit; 1 to 6), and the value beside each name (`bar_legend_values`). Plan
[`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md), phase B5.
In the viewer a tap on an entry hides its bar, and a second tap shows it; the choice is not saved, and the editor does
not react. A hidden bar keeps its place, without length and value; its entry is grey, with its value. In a stacked bar
the hidden segment leaves the total. With the shared scale from the values, a hidden series does not count for the
axis. The shared layout gives the same legend on the two engines (cases «B5: …» in
`tests/fixtures/bar-layout.json`); the font of each engine can change the columns that fit by one. The tags are
constant, except `p21.house` (from 800 to 2400 W and back every 60 s).

1. **web and LVGL** — `o_p21_right`
   Look at the chart.
   Correct if: the legend is one column at the right of the plot, from the top of the plot down: eight entries, each
   with its swatch, its name and its value aligned on the right («212 W», «0 W», «950 W»…). The value of «House» moves
   with the bar. The plot ends before the legend, and no text goes under it.
2. **web and LVGL** — `o_p21_top`
   Look at the chart.
   Correct if: the legend is over the plot, in three columns that read down, then right: «House», «Server», «Car» in
   the first column; «Heat pump», «Garage fridge», «Kitchen» in the second; «Office», «Lights» in the third. The plot
   starts under the legend.
3. **web and LVGL** — `o_p21_auto`
   Look at the chart.
   Correct if: the legend is under the plot, with as many columns as the longest name («Garage fridge») allows: 4 at
   this width, so two rows. No name ends with «…».
4. **web (viewer) and LVGL** — `o_p21_right`
   Tap the entry «Car», then the entry «House». Then tap them again.
   Correct if: after the first tap the entry «Car» is grey and its column stays empty. After the second, the «House»
   bar goes away and the axis gets shorter: the biggest bar is now «Heat pump» (950 W). The two entries stay grey with
   their values. A second tap on each brings back the bar and the colour. A swipe that starts on the chart still
   scrolls the page.
5. **web (viewer) and LVGL** — `o_p21_stacked`
   Tap the entry «Heat pump».
   Correct if: the «Heat pump» segment leaves the bar, the bar is shorter, and the axis follows the new total. The
   entry is grey with «950 W». A second tap brings it back.
6. **web and LVGL** — `o_p21_horizontal`
   Look at the chart.
   Correct if: horizontal bars with their names on the left, the legend in one column at the right, and the numbers
   of the axis under the plot, not under the legend.
7. **IDE** — the properties panel of a bar chart
   Select `o_p21_top` and open the section «Text».
   Correct if: under «Legend» the fields show «Top», «In columns», «3», and «Values in the legend» is off. A click on an
   entry of the legend in the editor selects the chart and hides nothing. Set the position to «Bottom»: the file loses
   `bar_legend_position`. Clear the box «Legend» at the top of the section: the legend fields go grey, with a text that
   says to turn the legend on.

## Charts ▸ Bar chart colours and quality (v_p22, phase B6, 12-12-2026)

The quality of each bar, the colour under zero, the track, the order and the automatic colours. Plan
[`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md), phase B6.
A bar whose value is not known (the tag is Bad, never received, or older than `stale_after_s`) is grey and dashed, as
long as its track, with «?» in place of its value. Its value does not count for the axis from the values. In a stacked
bar its segment is not drawn, and «?» stands over the column. In the editor this shows only with «Anteprima effetti».
`bar_sort` orders the bars side by side on their drawn length; the bars not known go last. `bar_track` draws the track
of each bar side by side. `negative_color` colours a bar under zero. The button «Automatic colours» of the properties
panel writes the colours of a palette tested on the background of the chart. The shared layout gives the same bars on
the two engines (cases «B6: …» in `tests/fixtures/bar-layout.json`). `p10.missing_get` is Bad on purpose (page
`v_p10`); `p22.never` has no source; `p22.written` changes only with the button «Write 150 W».

1. **web and LVGL** — `o_p22_quality`, just after the page opens
   Look at the chart.
   Correct if: «House» and «Heat pump» are coloured bars with their values. «Server» (Bad), «Car» (never received)
   and «Fridge» (never received) are grey dashed bars from the bottom to the top of the plot, with «?» over them. In
   the legend at the right the three have «?» in place of the value.
2. **web (viewer) and LVGL** — `o_p22_quality` and the button `o_p22_write`
   Push «Write 150 W». Wait 15 s.
   Correct if: after the push «Fridge» is a coloured bar with «150 W», and «150 W» in the legend. About 10 s later
   (`stale_after_s: 10`) it is grey and dashed again, with «?». «House» and «Heat pump» never go grey: their
   generator writes them at each round.
3. **web and LVGL** — `o_p22_stacked`
   Look at the chart.
   Correct if: the column has three segments (House, Heat pump, Garage fridge); there is no segment for «Server», and
   a grey «?» stands over the column. The axis goes to the total of the three segments. In the legend «Server» has
   «?».
4. **web and LVGL** — `o_p22_energy`
   Look at the chart for 20 s.
   Correct if: the longest bar is at the top. Each bar has a faint track of its colour from −3000 to 3000. «Grid» is
   red while it is −1200 W, and blue while it is 1800 W; when it changes, the order of the bars changes with it.
5. **web and LVGL** — `o_p22_sorted`
   Look at the chart, then tap the entry «A 0–100» in the legend.
   Correct if: the order is «B 0–10000», «A 0–100», «C 0–500»: on the length of the bar in its own scale (90 %, 30 %,
   8 %), not on the value (9000, 40, 30). After the tap the «A» bar has no length, but the order does not change.
6. **web and LVGL** — `o_p22_auto`
   Look at the chart.
   Correct if: nine bars of the same height on a light background, with the light palette: blue, orange, green,
   yellow, pink, dark green, violet, red, then blue again. Two neighbours never have the same colour.
7. **IDE** — the properties panel of a bar chart
   Select `o_p22_sorted`. In the section «Series», push «Automatic colours».
   Correct if: the three series get the dark palette (`#338ced`, `#e76624`, `#00a888`), because the background of
   the chart is dark. On `o_p22_auto` the same button does not change the colours. Each series has a second colour,
   with a dashed border: the colour under zero. «Order of the bars» and «Track behind the bars» are grey with
   «Stacked». In «Quality indicator», «Bad value: grey and «?»» and «Stale after» are there without a status tag.
   With «Anteprima effetti» off, `o_p22_quality` in the editor shows no grey bars.

## Charts ▸ Trend grid (v_p23, phase G1, 12-12-2026)

The grid of the bar chart on the trend, and the round numbers of the value axis. Plan
[`docs/plans/2026-12-10-grafici-trend-e-barre.md`](../../../docs/plans/2026-12-10-grafici-trend-e-barre.md), phase G1.
The numbers of the shared axis are always round (about 5 numbers). A scale from the values moves out to a multiple of
the step; a fixed scale (`y_min`/`y_max`) or a Y zoom keeps its ends. The horizontal lines are on the numbers, the
vertical lines on the 4 divisions of the time. `grid_style`, `grid_line_width` and `grid_major_every` are the fields
of the bar chart. `zero_line` is off when the field is absent. The shared module gives the same grid on the two
engines (`tests/fixtures/trend-grid.json`). `p23.signed` moves from −40 to 80 and back every 120 s.

1. **web and LVGL** — `o_p23_default`
   Look at the chart when the line has crossed zero.
   Correct if: the numbers at the right are round (for example −40, −20, 0, 20, 40, 60, 80 or −40, 0, 40, 80), with
   the same decimals. The horizontal lines are on the numbers. There is no zero line brighter than the grid.
2. **web and LVGL** — `o_p23_zero`
   Look at the chart.
   Correct if: one thin line (the grid colour at 50 %) is between two numbers. A brighter line is at 0.
3. **web and LVGL** — `o_p23_dashed` and `o_p23_dots`
   Look at the two charts.
   Correct if: `o_p23_dashed` has dashed lines of 2 px. `o_p23_dots` has dotted lines; its scale goes from 0 to 100
   (the numbers 0, 25, 50, 75, 100), with four thin lines between two numbers. The vertical lines of both have the
   same style.
4. **web and LVGL** — `o_p23_none` and `o_p23_own`
   Look at the two charts.
   Correct if: `o_p23_none` has no grid lines, but it has the numbers and a line at 0. `o_p23_own` has a column of
   orange numbers at the left (the scale of «Level»), round (for example 10, 15, 20, 25, 30).
5. **IDE** — the properties panel of a trend
   Select `o_p23_default`. Open the group «Style».
   Correct if: the section «Grid» has the style, the width, «Marked line every» and «Zero line» (off). Turn on «Zero
   line»: the chart in the editor shows the line at 0, and the file gets `zero_line: true`.

## Charts ▸ Trend series menu (v_p32, 15-12-2026)

The marker that stays at full screen, and the list of the traces. Plan
[`docs/plans/2026-12-15-trend-marker-e-menu-tracce.md`](../../../docs/plans/2026-12-15-trend-marker-e-menu-tracce.md).
It comes from a test on a panel (15-12-2026). At full screen the marker went away when the finger lifted: a finger
moves more than 8 px in a tap. With 13 traces only the first names of the legend were in view.
`o_p32_many` has 13 traces («Consumer line 1» … «Consumer line 13»: `p32.s01` … `p32.s13`, triangles from 0 to 100
with different periods). `o_p32_few` has
3 of them. The legend is one row, from the left edge to the buttons. A legend too long for its row becomes one
button, «Traces n/m».

1. **web and LVGL** — `o_p32_few`
   Look at the top row of the chart.
   Correct if: the three names are in the row of the buttons, on the left. There is no button «Traces». A tap on a
   name hides its line, as before.
2. **web and LVGL** — `o_p32_many`
   Look at the top row of the chart.
   Correct if: the row has one button «Traces 13/13» on the left, and no names. The button does not touch ↶, ⟲,
   «⬇ CSV» or ⤢.
3. **web** — `o_p32_many`, the list
   Push «Traces 13/13». Tap the row «Consumer line 5». Push «None», then «All». Tap outside the list.
   Correct if: the list has «All» and «None» at the top and 13 rows, each at least 44 px tall, with the colour, the
   name and a check mark. The list scrolls when it is taller than the window. The tap on «Consumer line 5» hides its line,
   and the button says «Traces 12/13». «None» hides all the lines («Traces 0/13»), «All» shows them. The list stays
   open after each tap. The tap outside closes it.
4. **web** — `o_p32_many`, ⤢ (expanded view)
   Open the expanded view. Look at the toolbar and at the top row of the chart.
   Correct if: the toolbar has no button for each trace, and «⬇ CSV», «⬇ PNG» and ✕ are in view. The chart has the
   button «Traces 13/13», and its list works as in check 3.
5. **LVGL** — `o_p32_many`, the list
   Tap «Traces 13/13». Tap a row. Drag the rows up. Tap «None», then «All». Tap outside the list.
   Correct if: the trend goes to full screen with the list open under the button: «All» and «None», then rows 44 px
   tall with the square of the colour and the name. A tap on a row empties its square and hides its line. The drag
   scrolls the rows, and hides or shows no trace. No text of the chart shows through the list. The tap outside
   closes the list, and puts no marker.
6. **web (finger) and LVGL** — `o_p32_few`, ⤢, a tap with a finger that moves
   Open ⤢. Put the finger on the plot, move it about 5 mm, lift it.
   Correct if: a marker «M1» stays where the finger lifts, with the values window of the three traces at its time.
   A drag across the plot ends with a marker in the same way.
7. **web (finger) and LVGL** — the same view, a tap on the marker, two markers
   Tap on the line of M1. Then tap two points.
   Correct if: the tap on the line removes the marker and its values window. With two markers the values window
   goes, and the measures between M1 and M2 show (the table on the web, the band on LVGL).

## Gauges ▸ Gauge basics (v_p24, phase 1, 13-12-2026)

The gauge drawn from one layout on the two engines. Plan
[`docs/archive/2026-12-12-revisione-gauge.md`](../../../docs/archive/2026-12-12-revisione-gauge.md), phase 1. No new
field: the look of the web gauge before phase 1, now also on the LVGL panel. Before, the panel drew an `lv_meter`: it
rounded the scale and the value to integers, drew on a square, ignored `show_value`, the ticks of the thresholds and
`bg_color`, and drew the zones at full opacity. The shared module is `gaugeLayout.ts` / `gauge_layout.rs`, with the
cases in `tests/fixtures/gauge-layout.json`. `p24.level` moves from 0 to 100 and back every 60 s; `p24.hz` is always
50.3, `p24.over` 130, `p24.under` −20, `p24.sp` 65; `p24.power` moves from 0 to 3000 and back every 90 s.

1. **web and LVGL** — `o_p24_default` and `o_p24_hz`
   Look at the two gauges, on the web and on the panel.
   Correct if: the two engines draw the same arc (270°, the opening at the bottom), the same needle and the same
   texts. `o_p24_hz` shows «50.3», and the needle is a bit to the right of the top, not on it. The numbers 49 and 51
   are under the ends of the arc.
2. **web and LVGL** — `o_p24_unknown`
   Look at the gauge.
   Correct if: it shows a grey «?» and «kW», only the grey track, and no needle. The hub is there.
3. **web and LVGL** — `o_p24_over` and `o_p24_under`
   Look at the two gauges.
   Correct if: `o_p24_over` shows «130», a full red arc, and a small red triangle after the right end of the arc,
   pointing down. `o_p24_under` shows «-20», no value arc, the needle at the start, and a small green triangle before
   the left end of the arc.
4. **web and LVGL** — `o_p24_full`
   Look at the gauge for one minute.
   Correct if: the arc has 5 numbered ticks (0, 25, 50, 75, 100) and three zones (green, yellow, red) that you can see
   through: they are lighter than the arc of the value. A yellow tick is at 70 and a red tick at 90. A short blue
   segment crosses the arc at 65. The arc of the value is green under 70, yellow from 70, red from 90.
5. **web and LVGL** — `o_p24_hidden` and `o_p24_flip`
   Look at the two gauges.
   Correct if: `o_p24_hidden` has no value and no unit, only the label «Level». `o_p24_flip` has 100 at the left and
   0 at the right; the arc of the value grows from the right end; the texts are not mirrored.
6. **web and LVGL** — `o_p24_colors` and `o_p24_small`
   Look at the two gauges.
   Correct if: `o_p24_colors` has a dark blue background with round corners, and the value, the unit, the label and
   the numbers 0 and 100 are amber. `o_p24_small` (100×100) shows the power without decimals, for example «1493»,
   with «W» under it and «Oven» at the top.
7. **web and LVGL** — `o_p24_half`
   Look at the gauge.
   Correct if: the arc is a half circle, from the left to the right through the top. Since 13-12-2026 (part 5 of the
   plan of the presets) the half circle fills the box: its ends are low in the box, the numbers 0 and 100 are at their
   sides and do not go out of the box, and the value is under the centre.

## Gauges ▸ Gauge drawing (v_p25, phase 2, 13-12-2026)

The drawing fields of the gauge, on the two engines. Plan
[`docs/archive/2026-12-12-revisione-gauge.md`](../../../docs/archive/2026-12-12-revisione-gauge.md), phase 2. An absent
field takes the value of the style; phase 2 knows only the classic style, the look of phase 1. The defaults are in
`gaugeStyle.ts` / `gauge_style.rs`, the layout in `gaugeLayout.ts` / `gauge_layout.rs`, with the cases in
`tests/fixtures/gauge-layout.json`. `p25.level` moves from 0 to 100 and back every 60 s; `p25.sp` is always 40;
`p25.step` jumps from 20 to 80 and back every 4 s; `p25.power` moves from 0 to 250, `p25.house` from 0 to 3000 and
`p25.big` from 0 to 10000.

1. **web and LVGL** — `o_p25_thick`
   Look at the gauge.
   Correct if: the track is 20 px wide, dark blue, with flat ends; the arc of the value is as wide, with flat ends.
   The red zone from 80 to 100 is pale (30 %). The yellow tick at 70 and the amber setpoint at 40 cross the whole
   track. The numbers 0, 25, 50, 75, 100 are out of the track, not on it.
2. **web and LVGL** — `o_p25_tapered`, `o_p25_triangle` and `o_p25_bare`
   Look at the three gauges.
   Correct if: `o_p25_tapered` has a thin track (4 px) and a needle wide at the hub and pointed at the tip, longer
   than the default; the hub is larger. `o_p25_triangle` has no needle and no hub: a small triangle out of the track
   points at the value. The numbers of the scale are out of the triangle (phase 5): they do not touch it. `o_p25_bare`
   has only the arc: the value is in the centre and «Room» is at the bottom.
3. **web and LVGL** — `o_p25_moving`
   Look at the gauge for 10 s.
   Correct if: every 4 s the needle and the arc move from 20 to 80 (or back) in about 1.5 s, fast at the start and
   slow at the end. The number changes at once, the needle follows it. On the panel the movement is smooth, not in
   steps.
4. **web and LVGL** — `o_p25_ticks` and `o_p25_dial`
   Look at the two gauges.
   Correct if: `o_p25_ticks` has the numbers 0, 50, 100, 150, 200, 250, with four short ticks between two numbers;
   the ticks are longer (12 px), 2 px wide and light grey. `o_p25_dial` has a dark disc under the scale with a grey
   ring of 3 px around it, one short tick between two numbers, and a tapered needle.
5. **web and LVGL** — `o_p25_small`, `o_p25_crowd` and `o_p25_nolabels`
   Look at the three gauges.
   Correct if: `o_p25_small` (100×100) has the ticks but no minor ticks and no numbers on the scale; 0 and 3000 are
   not there either, because the ticks are on. `o_p25_crowd` has numbers that never touch: some numbers are not
   there (for example 4000 and 5000), the others are round. `o_p25_nolabels` has 5 ticks and no number at all, not even 0 and
   100.
6. **IDE** — the properties panel of a gauge
   Select `o_p25_thick`. Open the group «Style».
   Correct if: the section «Style» has four parts, «Arc», «Needle», «Ticks and numbers» and «Dial», each with its
   colours and its measures. The fields that `o_p25_thick` does not write (for example the needle width) show the
   value of the style in grey italics. Write 10 in «Thickness (px)» of the arc: the field becomes grey, and the file
   has no `gauge_track_thickness` (10 is the value of the style).

## Gauges ▸ Gauge styles (v_p26 and v_p27, phase 3, 13-12-2026)

The styles «arc» and «ring», on the two engines. Plan
[`docs/archive/2026-12-12-revisione-gauge.md`](../../../docs/archive/2026-12-12-revisione-gauge.md), phase 3. The
gauges write `gauge_style` and no drawing field: each field takes the value of the style (`gaugeStyle.ts` /
`gauge_style.rs`). The rows have the five states of the plan: thresholds 70 (warning) and 90 (alarm), setpoint 75.
`p26.normal` is always 62, `p26.warn` 78, `p26.alarm` 95, `p26.over` 120, `p26.sp` 75; `p26.never` has no source.
`p26.power` moves from 0 to 250 W and back every 90 s; `p26.big` is always 7999. `v_p27` has the same two rows on a
light page.

1. **web and LVGL** — the row «Arc» of `v_p26` (`o_p26_arc_*`)
   Look at the five gauges.
   Correct if: each arc opens at the bottom (from −120° to 120°), it is thick, with round ends, on a dark track. There
   is no needle and no hub. The value is large in the centre, the unit «%» under it, the label «Level» in the gap at
   the bottom. The ticks of 70 and 90 and the amber triangle of the setpoint at 75 are out of the arc, not on it.
2. **web and LVGL** — the five states, in the two rows of `v_p26`
   Look at each column.
   Correct if: «Normal 62» has a green arc and no sign. «Warning 78» has a yellow arc and a yellow triangle with «!»
   over the value. «Alarm 95» has a red arc and a red triangle with «!». «Never received» shows «?» in grey, with no
   value arc and no sign. «Out of the scale 120» has a red full arc, the number 120, the red triangle with «!», and a
   small triangle after the end of the arc.
3. **web and LVGL** — the row «Ring» of `v_p26` (`o_p26_ring_*`)
   Look at the five gauges.
   Correct if: each ring is a full circle, thinner than the arc, with flat ends; the value arc starts at the top and
   goes clockwise. There is no min and no max. The label «Level» is under the ring and does not touch it.
4. **web and LVGL** — the row of the small sizes of `v_p26`
   Look at the five gauges, then wait for `p26.power` to go over 200 W.
   Correct if: in each gauge the value and «W» are inside the circle, smaller than in the rows above, and they do not
   touch the arc. «7999» fits in the arc of 100×100. Over 200 W the yellow triangle with «!» shows, also at 70 px.
5. **web and LVGL** — `v_p27`
   Open «Gauge styles, light page».
   Correct if: the tracks are light grey (not dark blue), and the texts are dark. The colours of the value, of the
   thresholds and of the sign are those of `v_p26`.
6. **IDE** — the properties panel
   Select `o_p26_arc_normal`. Open the group «Style».
   Correct if: the first field is «Gauge style», with «Arc». The angles show −120 and 120 in grey italics. «Needle»
   and «Dial» are two buttons with «+»: a click on one shows its fields. Choose «Classic»: the gauge becomes the
   classic one, and the file has no `gauge_style`. Open an old gauge of `v_p25` (it has `gauge_start_angle: -135`
   and `gauge_end_angle: 135`) and choose «Arc»: the arc opens from −120° to 120°, and the file has no angles.

## Gauges ▸ Gauge instrument (v_p28 and v_p27, phase 4, 13-12-2026)

The style «instrument», on the two engines. Plan
[`docs/archive/2026-12-12-revisione-gauge.md`](../../../docs/archive/2026-12-12-revisione-gauge.md), phase 4. The
gauges write `gauge_style: instrument` and no drawing field. Row 1 of `v_p28` has the five states of the plan on
0–120 bar: thresholds 70 (warning) and 90 (alarm), setpoint 75. `p28.over` is always 140; the other tags are those of
«Gauge styles». Row 2 has the sizes and the options. `v_p27` has the same five states at 170×170 on a light page.

1. **web and LVGL** — the gauge «Normal 62» of `v_p28` (`o_p28_normal`)
   Look at the gauge.
   Correct if: a dark dial with a grey bezel. The scale goes from −135° to 135°, with the numbers 0, 20 … 120 inside
   the ticks and one minor tick between two numbers. A yellow band goes from 70 to 90, a red band from 90 to 120;
   there is no track under the rest of the scale. The needle is thin and pointed, on a grey hub without a hole. The
   label «Pressure» and the unit «bar» are over the hub. The value «62» is in a dark window under the hub, with a thin
   grey border; the window does not touch the numbers 0 and 120. The setpoint at 75 is an amber mark across the
   scale.
2. **web and LVGL** — the five states, in row 1 of `v_p28`
   Look at each column.
   Correct if: «Normal 62» has a grey border on the window and no sign. «Warning 78» has a yellow border and a yellow
   triangle with «!» in the window, at the left of the value. The value is at the same place in the five gauges.
   «Alarm 95» has a red border and a red triangle. «Never received»
   shows «?» in the window, with no needle and no sign. «Out of the scale 140» has the needle at 120, the number 140,
   the red border, the red triangle, and a small red triangle after the end of the scale.
3. **web and LVGL** — the two gauges of 100×100 in row 2
   Look at them, then wait for `p26.power` to go over 200 W.
   Correct if: there are no minor ticks and no numbers. The value, the unit and the label fit in the dial and do not
   touch.
   Over 200 W the border of the window becomes yellow and the triangle shows.
4. **web and LVGL** — «0–250 W» and «0–100» in row 2
   Look at the ticks.
   Correct if: «0–250 W» has the numbers 0, 50 … 250 and four minor ticks between two numbers; the label «Power» does
   not touch the numbers 100 and 150. «0–100» has the numbers 0, 20 … 100 and one minor tick between two numbers.
5. **web and LVGL** — «Mirrored (flip_h), alarm 95» in row 2
   Look at the gauge.
   Correct if: the scale goes from right to left (0 at the bottom right). The texts are not mirrored. The red triangle
   is in the window, at the right of the value.
6. **web and LVGL** — the row «Instrument» of `v_p27`
   Open «Gauge styles, light page».
   Correct if: the dial is white with a light grey bezel, the window is light grey, the numbers and the texts are dark.
   The colours of the bands, of the borders and of the signs are those of `v_p28`.
7. **IDE** — the properties panel
   Select `o_p28_normal`. Open the group «Style».
   Correct if: «Gauge style» shows «Instrument». «Needle» and «Dial» show their fields, with no «+». There is no
   «Arc color». «Numbered ticks» shows 6 and «Minor ticks» shows 1, in grey italics. Select «0–250 W»: «Minor ticks» shows 4.

## Gauges ▸ Gauge ISA (v_p29 and v_p30, phase 5, 13-12-2026)

The style «isa» (ISA-101, high performance HMI), on the two engines. Plan
[`docs/archive/2026-12-12-revisione-gauge.md`](../../../docs/archive/2026-12-12-revisione-gauge.md), phase 5. The
gauges write `gauge_style: isa` and no drawing field. Row 1 of `v_p29` has the five states of the plan on 0–100 %:
thresholds 70 (warning) and 90 (alarm), setpoint 75. The tags are those of «Gauge styles». Row 2 has the sizes and the
options, and the ISA slider for comparison. `v_p30` has the same five states and a part of row 2 on a light page.

1. **web and LVGL** — the gauge «Normal 62» of `v_p29` (`o_p29_normal`)
   Look at the gauge.
   Correct if: a thin grey track goes from −135° to 135°. A wider, darker grey band is just inside the track, from 0
   to 70. Two short grey ticks cross the track at 70 and 90. The setpoint at 75 is an amber mark across the track.
   The pointer is a light grey triangle out of the track, at 62, with its point towards the centre. There is no
   needle to the centre, no hub and no value arc. The value «62» and the unit «%» are in the centre, with no box. The
   label «Level» is at the bottom, between the numbers 0 and 100. No part is green, yellow or red.
2. **web and LVGL** — the five states, in row 1 of `v_p29`
   Look at each column.
   Correct if: «Warning 78» has a yellow pointer, a yellow border around the value and a yellow triangle with «!» over
   it. «Alarm 95» has a red pointer, a full red box with the value in white, and a red triangle over it. The value is
   at the same place in the five gauges. «Never received» shows «?» in the centre, with no pointer and no box. «Out of
   the scale 120» has the red pointer at 100, the value 120 in the full red box, and a small red triangle after the
   end of the scale.
3. **web and LVGL** — the two small gauges, «70×85» and «100×100», in row 2
   Look at them, then wait for `p26.power` to go over 200 W.
   Correct if: the value, the unit and the label do not touch the band or the numbers. Over 200 W the pointer becomes
   yellow and the value gets its yellow border and the triangle.
4. **web and LVGL** — «Four thresholds: the band from 30 to 70», in row 2
   Look at the band.
   Correct if: the dark grey band goes from 30 to 70 only. Four grey ticks cross the track, at 10, 30, 70 and 90.
5. **web and LVGL** — «Mirrored (flip_h), alarm 95», in row 2
   Look at the gauge.
   Correct if: the scale goes from right to left (0 at the bottom right). The texts are not mirrored. The red pointer
   is near the bottom left, out of the track.
6. **web and LVGL** — «The ISA slider, for comparison (78)», in row 2
   Look at the slider and at «Normal 62» in row 1.
   Correct if: the two objects are grey and flat, with no green, yellow or red.
7. **web and LVGL** — `v_p30`
   Open «Gauge ISA, light page».
   Correct if: the track and the ticks are mid grey, the band is light grey, the numbers and the texts are dark, and
   the pointer of «Normal 62» is dark. The colours of the warning and of the alarm are those of `v_p29`.
8. **IDE** — the properties panel
   Select `o_p29_normal`. Open the group «Style».
   Correct if: «Gauge style» shows «ISA-101». «Needle» shows its fields, with «Triangle» in grey italics. «Dial» is
   behind a «+». There is no «Arc color».

## Gauges ▸ Gauge presets (v_p31, 13-12-2026)

The presets of the gauge, the accent and the font. Plan
[`docs/plans/2026-12-13-gauge-anteprime-e-preset.md`](../../../docs/plans/2026-12-13-gauge-anteprime-e-preset.md),
parts 1 to 5. A preset is a form: it writes the style, the drawing fields, the needle colour and the font, and it is
not saved in the project (the IDE knows it by comparing these fields). The colour of the value arc (`fill`) is the
accent, a menu of its own beside «Preset». Rows 1 and 2 of `v_p31` have the 18 forms at 130×110, at 62 on 0–100 %
(thresholds 70 and 90, setpoint 75); the label of each gauge is the name of its form. Row 3 has «Modern arc» with the 7
accents. Row 4 has the style «Classic» with the font `mono` (warning 78) and `serif` (alarm 95). The tags are those of
«Gauge styles».

1. **web and LVGL** — rows 1 and 2 of `v_p31` (`o_p31_classic` … `o_p31_isa101`)
   Look at each gauge.
   Correct if: each gauge is the form of its label. «Tapered classic» and «Dashboard» have a tapered needle;
   «Dashboard» has 6 numbers and minor ticks. «Arc with needle» has a long orange needle. «Thick arc» and «KPI ring»
   have a wide track, «Thin arc» a thin track with no numbers, «Quiet ring» a thin ring. «Digital ring» has its texts
   in a monospaced font, «Pressure gauge» in a serif font. «Dark instrument» has a dark dial, «Light instrument» a white
   dial with dark numbers and ticks, also on this dark page. «ISA-101» is grey with the triangle pointer.
2. **web and LVGL** — the forms with other angles: «Half circle with needle», «Half circle», «Quarter circle»,
   «Speedometer»
   Look at the four gauges.
   Correct if: the two half circles and the quarter fill their box, and no number or text goes out of it or touches
   another. The value of «Quarter circle» is near its centre, at the bottom right, over the label. «Speedometer» has a
   round dial with the scale on its top half.
3. **web and LVGL** — row 3 (`o_p31_acc_green` … `o_p31_acc_slate`)
   Look at the value arcs.
   Correct if: the arcs are green, blue, cyan, teal, indigo, violet and slate, as the labels. No arc is yellow, orange
   or red.
4. **web and LVGL** — row 4 (`o_p31_mono`, `o_p31_serif`)
   Look at the numbers, the value and the label.
   Correct if: all the texts of «Mono, warning 78» are monospaced, and all the texts of «Serif, alarm 95» have serifs.
   On LVGL the fonts are the same families as on web.
5. **IDE** — the menus «Preset» and «Accent»
   Select `o_p31_modern_arc`. Open the group «Style».
   Correct if: the first line of «Style» has «Preset» on the left and «Accent» on the right. «Preset» shows «Modern
   arc» with a small preview, «Accent» shows «Green» with a green dot. There is no «Arc color» in the group «Arc». The
   list of «Preset» is a grid of three columns with a preview of each form. For `o_p31_mono` and `o_p31_serif`
   «Preset» shows «Custom». For the instruments and «ISA-101» there is no «Accent», and «Preset» takes the line.
6. **IDE** — a form, then Ctrl+Z
   Select `o_p31_acc_blue`. In «Preset», choose «KPI ring», then «Half circle». Push Ctrl+Z two times, then Ctrl+Y one
   time.
   Correct if: the accent stays blue with each form. The first Ctrl+Z gives «KPI ring» again, the second gives «Modern
   arc». Ctrl+Y gives «KPI ring». The scale, the thresholds and the label do not change.
7. **IDE** — the accent
   Select `o_p31_modern_arc`. Open «Accent» and choose «Violet». Then open it again and, in «Other colour», write
   `#123456`.
   Correct if: each item of the list shows the gauge with that colour. After «Violet» the arc is violet, and «Preset»
   still shows «Modern arc». After `#123456` «Accent» shows «Custom». One Ctrl+Z gives «Violet» back.

## IDE ▸ Units of measure (IDE, web and LVGL, 13-12-2026)

The unit fields of the IDE are a list with a search. Plan
[`docs/plans/2026-12-13-quattro-semi-in-una-sessione.md`](../../../docs/plans/2026-12-13-quattro-semi-in-una-sessione.md),
part 3. The list is `tests/fixtures/units.json`, and the runtime reads the same file for the measures of the trend and
for the energy. A unit of the list is written as plain text; «Custom…» writes a free text. «from the tag» removes the
field. Do the checks that change the project on a **copy** of the project. The tags with a unit: `p15.wave` (%),
`p15.level` (m), `p16.power` (W), `p16.flow` (m³/h).

1. **IDE** — a copy, `v_p24`, `o_p24_hz` (unit `Hz`)
   Select the gauge. Open the unit field. Write `m3` in the search.
   Correct if: the field shows `Hz`. The list has the groups, and «from the tag» and «No unit» are at the top. With
   `m3` only «m³», «m³/h» and «m³/s» stay. A click on «bar» writes `unit: bar` in `project.yaml`, as plain text.
2. **IDE** — the same gauge, with the tag `p16.power`
   Set the tag to `p16.power`. Choose «No unit», then «from the tag: W».
   Correct if: with «No unit» the file has `unit: ''` and the gauge shows no unit. With «from the tag: W» the line
   `unit` goes away and the gauge shows `W` again, on web and on LVGL.
3. **IDE** — the same gauge
   Choose «Custom…». Write `  colpi/min  `. Push Enter.
   Correct if: a text field takes the place of the button, with ▾ at its right. The file has `unit: colpi/min`, with
   no spaces. With a second language in the project, the custom text can have a translation.
4. **IDE** — the other unit fields: a row of a table, ⚙ of a variable in the Tags tab, a member in the Types tab, an
   input of a symbol sheet, «+ new tag» from a tag field
   Open each unit field.
   Correct if: each one is the same list, with no «from the tag».
5. **web and LVGL** — a copy, `v_p15`, `o_p15_trend_one`
   Set «Axis unit» (group «Scale») to `m`.
   Correct if: `m` shows next to the top number of the axis, on web and on LVGL.
6. **web and LVGL** — `v_p16`, `o_p16_trend`, two markers 10 minutes apart
   Look at the integral of `p16.flow` and of `p16.power`.
   Correct if: the flow shows about `1.00 m³` (never `km³`), the power about `200 Wh`.
7. **web and LVGL** — `v_p17` to `v_p22`, the bar charts
   Look at the values on the bars.
   Correct if: there is a space between the number and the unit: `50 W`, `12 %`.

## IDE ▸ Hot deploy (IDE and panel, 13-12-2026)

The Deploy button asks how: «Hot deploy» applies the differences only, «Deploy with restart» closes the project and
opens it again. Plan
[`docs/plans/2026-12-13-quattro-semi-in-una-sessione.md`](../../../docs/plans/2026-12-13-quattro-semi-in-una-sessione.md),
part 5. Use a project generated from this template, connected to a panel with the same version. The validator has
global scripts with a `state` (`p5_pumps_sim`, page `v_p5`): they show if a script started again. Do the checks
that change the project on a **copy** of the project.

1. **IDE** — the Deploy button, nothing changed
   Push Deploy.
   Correct if: the window shows the panel, «Hot deploy» first with «Nothing to restart», and «Deploy with restart».
2. **panel** — `v_p5`, then add a tag in the IDE
   Look at `p5.counter`. Add a tag, save, and push «Hot deploy».
   Correct if: `p5.counter` goes on from its value, it does not start again from 0. The panel log has no new
   «starting … task» line of the sources.
3. **IDE** — a copy, Project settings ▸ page size
   Change the page width. Push Deploy.
   Correct if: «Hot deploy» is off and says «the page size changed». «Deploy with restart» works.
4. **IDE** — «deploy on save» on
   Change a page and save.
   Correct if: the deploy is hot: `p5.counter` goes on. With a change that cannot go hot, the bar next to Deploy says
   why, and the panel stays as it was.
5. **web** — a browser on the panel page, during a hot deploy that changes a page
   Look at the page.
   Correct if: the page changes within a second, without the «restarting» screen.
6. **IDE** — a local IDE connected to the panel with a **project user** (not the device Admin), «deploy on save» on
   (18-12-2026, collaudo of the dev.52)
   Change a page and save. Then push Deploy and choose «Deploy with restart».
   Correct if: the save does a hot deploy: no window opens, the bar under the header says «They apply now on the
   panel too». The deploy with restart stops before it touches anything, and a window says that the hot deploy
   without users works and the others need the device Admin or the IDE in the cloud.
7. **IDE** — the same connection, a change that cannot go hot (a copy, Project settings ▸ page size)
   Save twice.
   Correct if: no window opens at any save. The bar under the header is amber, not green: «The panel did NOT receive
   them: …» with the reason and a «Deploy…» button. «Deploy…» opens the deploy window. The reason stays next to Deploy
   too.

## Reports ▸ Report with sections (IDE and panel, 15-12-2026)

A report is a list of sections. Plan
[`docs/archive/2026-12-15-report-a-sezioni.md`](../../../docs/archive/2026-12-15-report-a-sezioni.md). The project has
one report, `v_report_sections`, with one section of each type: text, summary, two charts, energy, statistics, table,
alarms. A report is not a page: open Configuration → Report. The panel makes the report, because the history is
there. Let the project run for 10 minutes before the first check, so that the history has data.

1. **IDE** — Configuration → Report, `v_report_sections`
   Look at the form.
   Correct if: «Look» shows the logo `p6-photo.png`, a teal accent colour, the subtitle and «Landscape». There are 8
   section cards in the order of the list above. Each card has its title, ▲, ▼ and ×.
2. **IDE** — the same report
   Push «PDF preview».
   Correct if: the PDF shows in a frame below the buttons, in less than 5 seconds. «Saved» stays in the header: the
   preview saves nothing. «Open in a tab» opens the same PDF in a browser tab.
3. **PDF** — the preview, page 1
   Look at the page.
   Correct if: the title is teal, the logo is at the top right, the subtitle is below the period. The summary has 5
   or more rows: the maximum of `p16.power` with its time, the mean, two times in hours (unit `h`), and one row for
   each day for «Highest level of the day».
4. **PDF** — the two charts
   Look at «Flow and pressure» and «Power per 5 minutes».
   Correct if: the first chart has two lines and a legend with two names. The second has bars. The labels of the
   time axis show only the time (`14:23`) when the period is in one day. No label goes out of the chart on the left.
5. **PDF** — the section «Energy»
   Look at the two tables.
   Correct if: the first table has the totals of the period in kWh and the self-sufficiency in %. The second has the
   consumers from the largest, with «Not attributed» as the last row.
6. **IDE** — a copy of the project, the same report
   In the summary, change the measure of the first row to «Time above the threshold». Then change it back.
   Correct if: a threshold field shows with `0` in it. It goes away with a measure that has no threshold.
7. **IDE** — a copy, the same report
   Push ▼ on the first card. Push × on the last card. Push «PDF preview».
   Correct if: the preview shows the text as the second section and has no alarms table. `project.yaml` does not
   change until Save.
8. **IDE** — a copy
   Push «+ New report». Add the tag `p16.power`. Push «Change to sections».
   Correct if: before the button, the form shows the tags, «Rows every» and «Alarms of the period». After it, the
   form shows three cards: statistics, table, alarms, and the three fields are not there. After Save the report has
   `sections` and `tags: []`.
9. **IDE** — a copy
   In a summary row write the tag `p11.grid_w`, which has no history. Save. Open the findings of the validator.
   Correct if: there is one warning with the name of the tag: the tag has no history. The report is still made, and
   that row has no value.
10. **Panel** — Configuration → Report on the IDE connected to the panel
    Push «▶ Generate now». Download the PDF and the Excel.
    Correct if: the PDF is the same as the preview, with later numbers. The Excel has one sheet for each section, and
    the sheets of the charts hold the numbers of the charts.
11. **PDF** — the section «Alarms», after an alarm of `v_p14` went on in the period
    Look at the column «Message».
    Correct if: the message is a text («Inverter temperature high»), not a key in braces (`{{t1416}}`).

## IDE ▸ History from the catalogue (IDE, 18-12-2026)

The catalogue says which groups of a model go to the history: `"history": true` on the registers of the group. For
the inverters, `main` does and `diagnostics` does not. «From catalogue…» / «Dal catalogo…» puts the choice on the
**variable** (`member_history`, one entry for each leaf), never on the type: the types are shared, and the other
variables of the same type do not change. Plan
[`docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`](../../../docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md),
phase P9. It is a function of the IDE: there is no page. The checks use a **copy** of the project. No inverter and no
simulator are necessary: the rows show no value, and that is correct.

1. **IDE** — the copy, Communication → Protocols, a new Modbus TCP bus to `127.0.0.1`, «+ From catalogue…»
   Choose «ZCS Azzurro 1PH HYD3000–6000 ZSS».
   Correct if: the group `main` shows «· history» («· storico») after its count, with a tooltip. The group
   `diagnostics` shows no marker. A Pixsys model (for example ATR244, on an RTU bus) shows no marker.
2. **IDE** — the same window
   Tick `diagnostics` too, and push «Add to the bus». Do not save.
   Correct if: in the mappings of the device, every row `azzurro_hyd_zss_1.main.*` has the history box on, and every
   row `azzurro_hyd_zss_1.diagnostics.*` has it off.
3. **IDE** — the same device
   Remove the row `main.pv1_power` with ✕. Switch off the history box of `main.pv2_power`. Switch on the history box
   of `diagnostics.battery_cycles`. Save.
   Correct if: in the Variables tab, `azzurro_hyd_zss_1` has the history off on the root. Its leaves of `main` have it
   on, but `main.pv2_power` has it off. `diagnostics.battery_cycles` has it on, the other leaves of `diagnostics` off.
   The validator of the project shows no warning «points to a leaf that does not exist». In the Types tab, the
   members of the types `zcs_azzurro_hyd_zss__*` have no history setting.
4. **IDE** — the same bus, «+ From catalogue…», the same model, unit id 2, only `main`
   Add it and save.
   Correct if: the new variable `azzurro_hyd_zss_2` has the history on for every leaf of `main`, `pv1_power`
   included. `azzurro_hyd_zss_1` does not change: `main.pv2_power` is still off, and its types are the same as after
   check 3. (The type of `main` gets a new name with `_v1`, and a warning says so: check 3 removed a member from the
   first one.)

Delete the copy after the checks.

## IDE ▸ Third-party licences (IDE, panel and cloud, 17-12-2026)

Every copy of ClearHMI carries `THIRD-PARTY-NOTICES.txt`: the licences of the crates, npm packages, fonts, icons and
firmware of other authors. Plan
[`docs/plans/2026-12-17-avvisi-delle-dipendenze.md`](../../../docs/plans/2026-12-17-avvisi-delle-dipendenze.md).
It is not a function of the project: there is no page for it. Any project works, also no project.

1. **IDE** — the account menu, above the project list (and in the console)
   Open the menu.
   Correct if: «Third-party licences» («Licenze di terze parti») is the last entry, below «Log out» and above the
   build signature.
2. **IDE** — the same entry
   Push it.
   Correct if: a new tab opens `/THIRD-PARTY-NOTICES.txt`. The first line is «ClearHMI — Licenze dei componenti di terze
   parti», with the dash and the accents right (no `â€”`, no `Ã `). The entry «async-opcua 0.18.0» says
   «Licence: MPL-2.0» and has a «Source:» link. The entries «lvgl», «lvgl-sys» and «s7» link to the ClearHMI repository.
3. **panel** — a browser on `https://<panel>:7443/THIRD-PARTY-NOTICES.txt`, not logged in
   Open the address.
   Correct if: the file opens with no login, with the accents right.
4. **cloud** — the home page, not logged in
   Look at the card «And the third-party components?» and at the footer. Push the two links.
   Correct if: each link opens the same file, with the accents right, in Italian and in English.
5. **panel** — a shell on a panel with the container image
   Run `podman exec sws-runtime ls /usr/share/hmi/licenza`.
   Correct if: the list has `LICENSE`, `LICENSING.md` and `THIRD-PARTY-NOTICES.txt`.
6. **Tiny TY** — the package `dist/sws-<version>-tiny-ty-armv7.tar.gz`
   Run `tar tzf` on it.
   Correct if: `THIRD-PARTY-NOTICES.txt` is in the root of the package, next to `LICENSE`.
7. **Tiny TY** — a shell on the device, after `install.sh` (19-12-2026)
   Run `ls /usr/share/hmi/licenza`.
   Correct if: the list has `LICENSE`, `LICENSING.md` and `THIRD-PARTY-NOTICES.txt`, as in the container image.

## Device ▸ Licences in the control panel (web and LVGL, 19-12-2026)

The section «Licenze» / «Licences» of the device control panel: the licensing of ClearHMI in the panel's language, the
AGPL-3.0 text, and the third-party notices. Plan
[`docs/archive/2026-12-19-licenze-nel-pannello-di-controllo.md`](../../../docs/archive/2026-12-19-licenze-nel-pannello-di-controllo.md).
It is not a function of the project: there is no page. Any project works, also no project.

1. **LVGL viewer** — the control panel on the device's screen (hold the corner, then the PIN)
   Push «Licenze». Read the text, scroll it. Push «AGPL-3.0», then «Terze parti».
   Correct if: «Licenze di ClearHMI» shows only the Italian half (the English one with an English project), with the
   titles in blue and no Markdown (`**`, `` ` ``, `[…](…)`). «AGPL-3.0» starts at the top with «The official licence
   text is in English» / «Il testo ufficiale della licenza è in inglese» and «GNU AFFERO GENERAL PUBLIC LICENSE».
   «Terze parti» shows a QR code and the address under it: `<scheme>://<device IPv4>:<port>/THIRD-PARTY-NOTICES.txt`.
   The nine sections of the menu fit the screen.
2. **phone** — on the device's network
   Scan the QR code of step 1.
   Correct if: the phone opens the third-party notices, with the accents right.
3. **web viewer** — the control panel of a panel with the web engine, or a browser on `http://<panel>:7443`
   Open the control panel, push «Licenze», then the three tabs and «Apri in una scheda».
   Correct if: the texts are as in step 1, in lines of at most about 80 characters. «Terze parti» shows the whole
   file in a fixed-width box; «Apri in una scheda» opens `/THIRD-PARTY-NOTICES.txt`.

## Security ▸ OPC UA client certificate (IDE and runtime log, 18-12-2026)

The OPC UA client certificate of each source (`opcua-pki/<source>/own/cert.der` in the project directory). A **new**
certificate has the subject CN «SWS Runtime», O «SWS», OU = the source id, C «IT», no ST, and a validity of 5 years.
A certificate that exists stays. An expired certificate, or one that expires within 30 days, is made again. Plan
[`docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`](../../../docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md),
phase P10. The template has no OPC UA source: there is no page. The checks use a **copy** of the project on a local
runtime (`./scripts/start_editor_develop.sh` or `./scripts/start_runtime.sh`), and a shell with `openssl` on the same
PC.

1. **IDE** — the copy, Communication → Protocols
   Add an OPC UA server source `opcua_srv` on port 14841, with one node on the tag `p12.step`. Add an OPC UA client
   source `opcua_cert`: endpoint `opc.tcp://127.0.0.1:14841/`, security policy `None`, anonymous, «Accetta qualsiasi
   certificato del server (sconsigliato)» / «Accept any server certificate (not recommended)» off. Save.
   Correct if: the runtime log has the INFO line «opcua: new client certificate created», with `source=opcua_cert`, a
   `thumbprint` of 40 hexadecimal characters and a `valid_until` 5 years from today.
2. **shell** — the directory of the copy
   Run `openssl x509 -inform der -in opcua-pki/opcua_cert/own/cert.der -noout -subject -dates -fingerprint -sha1`.
   Correct if: the subject is `CN = SWS Runtime, O = SWS, OU = opcua_cert, C = IT`, with no `ST` and no `Dublin`.
   `notAfter` is 5 years after `notBefore`. The SHA-1 fingerprint is the `thumbprint` of step 1 (openssl writes it in
   upper case, with colons).
3. **IDE** — the copy, the card of `opcua_cert`
   Restart the source: turn its switch «Attiva» / «On» off, save, turn it on, save. Do this each time a step
   below says «restart the source».
   Correct if: there is no new line «new client certificate created», and the SHA-1 fingerprint of step 2 is the same.
4. **shell** — the directory of the copy
   Put in a certificate of the old kind that expires in 10 days:
   `openssl req -x509 -newkey rsa:2048 -nodes -keyout opcua-pki/opcua_cert/private/private.pem -out old.pem -days 10
   -subj "/C=IE/ST=Dublin/O=SWS Runtime/CN=SWS Runtime"`, then
   `openssl x509 -in old.pem -outform der -out opcua-pki/opcua_cert/own/cert.der`. Restart the source.
   Correct if: the log has the INFO line «opcua: client certificate renewed», with `old_certificate="expires on …"`
   (the date in 10 days), a new `thumbprint`, and a `valid_until` 5 years from today. The command of step 2 shows the
   new subject again.
5. **shell** — the same, with `-days 60` in place of `-days 10`. Restart the source.
   Correct if: there is no line «renewed». The command of step 2 shows `C = IE, ST = Dublin`: a certificate that is
   good for more than 30 days stays.
6. **IDE** — the copy, the card of `opcua_cert`, «Sfoglia server» / «Browse server»
   Push it.
   Correct if: the browse shows the nodes of `opcua_srv`. The log has no INFO line about a certificate: a temporary
   client logs at DEBUG only.

Delete the copy after the checks.

## Security ▸ Remote access to the panel (IDE, web viewer and runtime log, 18-12-2026)

From outside the panel's networks the viewer asks for a login, and only a user with «Accesso remoto» / «Remote
access» gets in. Inside them the viewer stays anonymous, as before. «Inside» = the loopback, or an address in a subnet
of a network card of the panel. Plan `2026-12-17-link-remoto-al-sinottico`, phase L1. The template has no users (see
step 3 of «Before you start»). The page `v_p39` («Phone ▸ Remote link») shows who is signed in. The checks use a
**copy** of the project on a local runtime (`./scripts/start_runtime.sh`), a PC
of the same LAN, and a phone **on mobile data** (Wi-Fi off) or a PC on another network, that can reach the runtime
(a port forwarding, or a VPN on another subnet).

⚠ Do not do these checks on a plant in service, and do not open a port of a real plant to the Internet for them.

1. **IDE** — the copy, Configuration → Security → Users
   Add two users, both Operator: `op_lan` and `op_remote`. Look at the new column «Accesso remoto» / «Remote
   access».
   Correct if: the box is off for both. Turn it on for `op_remote`, push the Save of the header. The green bar shows,
   and `users.yaml` of the copy has `remote_access: true` only under `op_remote`.
2. **web viewer** — the PC of the LAN, `https://<runtime>:7443`
   Open the page without signing in.
   Correct if: the synoptic shows as an anonymous Viewer, as before. Signing in as `op_lan` works.
3. **web viewer** — the phone on mobile data, `https://<public address>:7443`
   Open the page.
   Correct if: the sign-in screen shows at once, with the line «Sei fuori dalla rete del pannello…» / «You are
   outside the panel's network…», and with no «Cancel». No value of the plant shows before the login.
4. **web viewer** — the phone, the same screen
   Sign in as `op_lan`.
   Correct if: the screen says «Questo utente non ha l'accesso remoto…» / «This user has no remote access…», not
   «wrong credentials». The runtime log has a WARN line «login from outside the panel's networks refused», and
   `audit.jsonl` has a row `auth.login_remote_refused` for `op_lan`.
5. **web viewer** — the phone, the same screen
   Sign in as `op_remote`.
   Correct if: the synoptic shows, the values move, and a command an Operator can give works.
6. **IDE** — the copy, Users
   Turn off «Remote access» of `op_remote`, Save. On the phone, give the same command.
   Correct if: within a few seconds the values stop and the phone shows the sign-in screen again, with the line
   «Questo utente non ha l'accesso remoto…» / «This user has no remote access…». A command given in those seconds is
   refused (the socket answers `accesso_remoto_negato`).
7. **shell** — the phone or the outside PC
   `curl -k https://<public address>:7443/api/project` and `curl -k -H 'X-Forwarded-For: 127.0.0.1'
   https://<public address>:7443/api/tags`.
   Correct if: both answer `401` with `"error":"login_richiesto"`. From the PC of the LAN the first answers as before.
8. **panel** — a real panel only, after the update
   Look at the kiosk or the LVGL viewer of the panel.
   Correct if: nothing changes: they talk to the runtime on `127.0.0.1`, which is inside.

Delete the copy after the checks.

## Security ▸ Users to the panel keep the panel passwords (IDE and runtime, 19-12-2026)

Anomaly A1 of the dev.53 collaudo on the TC620: «Aggiorna utenti sul dispositivo» / «Update users on the device»
gave `admin` the password of the IDE project, and the IDE could not sign in any more. Plan
`2026-12-19-utenti-password-del-pannello`. The checks use a **copy** of the project in a local IDE
(`./scripts/start_editor_develop.sh`) and a local runtime (`./scripts/start_runtime.sh`), connected from
Configuration → Instance → Device → Connection.

⚠ Do not do these checks on a plant in service. Write down the password of `admin` on the runtime before you start.

1. **IDE** — the copy, Configuration → Security → Users
   Add `admin` (Admin) with a password **other** than the one on the runtime, and turn on «Accesso remoto» / «Remote
   access». Push the Save of the header.
   Correct if: the green bar shows.
2. **IDE** — Device → Connection, «Aggiorna utenti sul dispositivo» / «Update users on the device»
   Read the question.
   Correct if: it names `admin` as a user that would get another password, and it has two choices. «Invia, tieni le
   password del dispositivo» / «Send, keep the device's passwords» is the first one. Choose it.
3. **web viewer** — `https://localhost:7443`
   Sign in as `admin` with the password **of the runtime**.
   Correct if: the login works. `users.yaml` of the runtime has `remote_access: true` under `admin`, the same
   `password_hash` as before, and no `must_change_password: true`.
4. **IDE** — the copy, Users
   Turn off «Remote access» of `admin`, Save. Make a deploy with «Sostituisci anche gli utenti» / «Replace users too»
   **off**.
   Correct if: after the deploy a yellow bar says that the users were not sent and names `admin`, with the button
   «Aggiorna utenti sul dispositivo». The button asks the question of step 2; ✕ closes the bar.
5. **IDE** — the same, with «Sostituisci anche gli utenti» **on**
   Make the deploy.
   Correct if: the deploy question names `admin` with the box «Tieni le password del pannello» / «Keep the
   panel's passwords» on. With the box on,
   the password of the runtime still works after the deploy. With the box off (a second deploy), the password of the
   project works, and the runtime asks to change it if the project says so.

Delete the copy after the checks, and put back the password of `admin` on the runtime.

## Security ▸ The cloud user on the remote screen (cloud IDE, console, web viewer and audit, 18-12-2026)

The remote screen (the Viewer button of the cloud IDE or of the console) enters as the cloud user, `cloud:<email>`,
with the role of the company of the panel: Amministratore → Admin, Sviluppatore → Operator, platform administrator
→ Admin. For the panel the remote screen is always «from outside». Plan `2026-12-17-link-remoto-al-sinottico`, phase
L2. The checks need a **test panel** paired with the code to a cloud company, with a copy of this template deployed
on it, the cloud gateway and the panel on the same version, and two cloud accounts of that company: one
Amministratore, one Sviluppatore. Use the page `v_p39` («Phone ▸ Remote link»): this list calls `p39.pump` (threshold
Operator) `pompa`, and `p39.oven` (threshold Admin) `forno`. `r_p39_user` and `r_p39_role` show who you are. Add the
users `op_lan` and `op_remote` of the section above.

⚠ Do not do these checks on a plant in service.

1. **cloud IDE** — the Sviluppatore, the panel's Viewer button
   Open the remote screen. Write `pompa`, then try `forno`.
   Correct if: the screen opens without a panel login. `pompa` is written; `forno` opens the sign-in and
   is not written: the viewer does not send a write that the role does not allow. The panel's `audit.jsonl` has
   `tag.write` with `actor` `cloud:<email of the Sviluppatore>`.
2. **cloud IDE** — the Amministratore, the same screen
   Write `forno`.
   Correct if: the write works, and the audit says `cloud:<email of the Amministratore>`.
3. **cloud console** — the platform administrator, Pannelli → ↗
   Write `forno`.
   Correct if: the write works: the platform administrator is Admin.
4. **web viewer** — the remote screen of the Sviluppatore
   Push «Critical» (`o_p39_critical`, critical, with a reason).
   Correct if: the confirmation and the reason are asked, the password is not. The audit row has the reason.
5. **web viewer** — the remote screen
   Sign in as `op_lan`, then as `op_remote`.
   Correct if: `op_lan` is refused with «Questo utente non ha l'accesso remoto…» / «This user has no remote
   access…»; `op_remote` enters, and the audit then says `op_remote`.
6. **cloud console** — change the role of the Sviluppatore to Amministratore, then reload the remote screen
   Write `forno`.
   Correct if: the write works after the reload, with no new login.
7. **shell** — a PC of the panel's LAN
   `curl -k -X PUT -H 'Content-Type: application/json' -H 'X-SWS-Remote-Screen: 1' -H 'X-SWS-Remote-User: x' -H
   'X-SWS-Remote-Role: Admin' -d '{"value":true}' https://<panel>:7443/api/tags/p39.oven`.
   Correct if: `403`: from the LAN those headers count for nothing.
8. **web viewer** — the remote screen of the Amministratore
   Panel → «Reset» of the control panel, the full one.
   Correct if: the full reset is refused, as before: only the reset that keeps the cloud is offered.

## Security ▸ The link of the panel's screen (phone, cloud, web viewer and audit, 18-12-2026)

The link `https://<gateway>/open/<panel>#pagina=<id>` opens the remote screen of a panel on one page, after the
cloud login or the login of a panel user with «Remote access». Plan `2026-12-17-link-remoto-al-sinottico`, phase L3.
The checks need the **test panel** and the users of the two sections above (`op_lan` without «Remote access»,
`op_remote` with it, the Amministratore of the company). This list calls the page `<id>`: use `v_p39` («Phone ▸
Remote link»). It is not the home page and not a phone page, and it shows who is signed in.

⚠ Do not do these checks on a plant in service.

1. **phone** — mobile data, Wi-Fi off, no cloud session in the browser
   Open `https://<gateway>/open/<panel>#pagina=<id>`.
   Correct if: the cloud login opens (with the PIN and «Ricordami» where the gateway offers them), and the line
   «Entra per aprire lo schermo del pannello.» / «Sign in to open the panel's screen.».
2. **phone** — the same page
   Sign in as the Amministratore, with the two-step check if the account has it.
   Correct if: the panel's screen opens in the same tab, on the page `<id>`, not on the home page and not on a phone
   page. A command works as in the section above.
3. **phone** — the same link, with `#pagina=<the name of the page>` instead of the id
   Correct if: the same page opens. The link reads the name **as written in the file**: in this template each name is
   a token, so the name of `v_p39` is `{{t0039}}` (`#pagina=%7B%7Bt0039%7D%7D`). «Remote link» does not open it.
4. **phone** — the same link, with `#pagina=nessuna`
   Correct if: the home page opens, with the notice «La pagina «nessuna» del link non c'è…» / «The page «nessuna» of
   the link is not there…» for a few seconds.
5. **phone** — a new private window, the link, then «Entra con un utente del pannello» / «Sign in with a user of
   the panel»
   Sign in as `op_lan`, then as `op_remote`.
   Correct if: `op_lan` is refused with «Pannello non raggiungibile o credenziali errate.» (the one text of decision
   13, phase D7); `op_remote` opens the screen on `<id>`. The values change live, and a command on one of the two
   bool tags works and stays working after 1 minute (the tag socket stays open). The gateway's log of activities has
   `pannello.schermo_negato` for `pannello:op_lan` with `"motivo":"accesso_remoto_negato"` (the real reason stays on
   the server), and `pannello.schermo` with `pannello:op_remote`; the panel's `audit.jsonl` has
   `auth.login_remote_refused` for `op_lan`, `auth.login` for `op_remote`, and `tag.write` with actor `op_remote` and
   `"via":"ws"`.
6. **phone** — a new private window, the panel user form
   Give a wrong password eleven times.
   Correct if: the first ten say «Pannello non raggiungibile o credenziali errate.»; the eleventh says «Troppi
   tentativi falliti. Riprova tra …s.».
7. **cloud console** — Pannelli → turn off «Schermo remoto» of the test panel; then open the link with a session
   Correct if: the page «Lo schermo non si apre» says the screen is turned off in the console. Turn it on again.
8. **phone** — unplug the network of the test panel; open the link
   Correct if: the page says the panel is not connected. «Riprova» opens the screen when the panel is back.
9. **phone** — open the screen from the link, wait until the session ends (or sign out of the cloud in another tab),
   then reload `https://<gateway>/screen/<panel>/`
   Correct if: the page goes to the link `/open/<panel>` and asks for the login, not a text error.
10. **web viewer** — a PC of the panel's LAN
    Open `https://<panel>:7443/#pagina=<id>`.
    Correct if: the viewer opens on the page `<id>`.
11. **phone** — a new private window, no cloud session; the panel user form with `op_remote` and its right password
    on: `https://<gateway>/open/non-esiste`; the test panel with «Schermo remoto» off (step 7); the test panel
    unplugged (step 8)
    Correct if: the three answers are the same text as a wrong password, «Pannello non raggiungibile o credenziali
    errate.» / «Panel not reachable or wrong credentials.». The text names no panel. Decision 13 of 18-12-2026,
    phase D7: before the cloud login nobody finds out which panel names exist.
12. **phone** — signed in to the cloud as the Amministratore, open the three links of step 11
    Correct if: the pages say why, as in steps 7 and 8 (the screen is turned off, the panel is not connected). For
    `non-esiste`: «Il pannello «non-esiste» non c'è, o non è della tua azienda.». On the page of the screen turned
    off, push «Entra con un utente del pannello» and sign in as `op_remote`: the text says again that the screen is
    turned off. The clear texts stay after the cloud login, for the panels of the company.

## Security ▸ «Copia link» and the QR of the screen (IDE, cloud console and phone, 18-12-2026)

«Copia link» copies the link of the panel's screen and shows its QR. Plan `2026-12-17-link-remoto-al-sinottico`,
phase L4. Use the copy of this template and the test panel of the section above, with the same page `<id>`.
Step 7 uses the local stack, not the panel.

⚠ Do not do these checks on a plant in service.

1. **cloud IDE** — the copy open, connected to the test panel; open the page `<id>` in the editor
   Click «Copia link» next to «Viewer».
   Correct if: a window «Link allo schermo» / «Link to the screen» opens with a QR, the link
   `https://<gateway>/open/<panel>#pagina=<id>` in clear and the green bar «Link copiato negli appunti.». The text
   names the page. Paste the clipboard in a new tab: the same link.
2. **phone** — scan the QR of step 1
   Correct if: the link of step 1 opens; after the login the screen opens on `<id>`.
3. **cloud IDE** — open a faceplate of the copy in the editor, then «Copia link»
   Correct if: the link has no `#pagina=`, and the text says that the home page opens.
4. **cloud IDE** — make the window narrow (below 1024 px), open the «⋯» menu of the header
   Correct if: «Copia link» is an item of the menu, under «Viewer». The window of the link stays open when the menu
   closes.
5. **cloud console** — Pannelli
   Correct if: the 🔗 button is next to ↗ of the test panel, and also on a panel that is not connected. It is not
   there with «Schermo remoto» off or with a suspended panel. The link is `https://<gateway>/open/<panel>`.
6. **local IDE** — `https://<panel>:7444`, the copy open, the page `<id>` open, «Copia link»
   Correct if: the link is `https://<panel>:7443/#pagina=<id>`, and the text says that from outside the panel's
   network the viewer asks for the login.
7. **local IDE** — `https://localhost:7444` (the local stack, `start_runtime.sh`), «Copia link»
   Correct if: the link is `https://localhost:7443/…`, and a yellow note says that a phone cannot open it.
8. **local IDE** — `https://localhost:8460` (`start_editor.sh`, no runtime connected), «Copia link»
   Correct if: for a moment the window says «Controllo che il viewer del pannello risponda…»; then a red text says
   «Il viewer https://localhost:8459 non risponde. Il link non è copiato…». There is no QR and no link, and the
   clipboard is not changed. «Riprova» / «Try again» checks the same address again, and fails again. Close the
   window, connect the IDE to the test panel (Configurazione → Istanza → Device → Connessione) and push «Copia link»
   again: the link of step 6 is copied, with the green bar. Phase D7, 18-12-2026: the same check as the Viewer
   button.

## Security ▸ The screen on an origin of its own (cloud, `--gateway-schermo-host`, 18-12-2026)

With `--gateway-schermo-host` the gateway serves the panel screens only on their own host, for example
`hmi.sws.soligo.net`. Plan `2026-12-17-link-remoto-al-sinottico`, phase L5. Use the copy of this template and the
test panel of the sections above.

⚠ Do these checks only after the main session has turned the option on (`deploy/vps/STATO.md`, «Nomi»). Before
that, step 1 must open the screen on the IDE's host, as before. Do not do these checks on a plant in service.

1. **cloud IDE** — the copy open, connected to the test panel; click «Viewer»
   Correct if: the new tab opens on `https://hmi.sws.soligo.net/screen/<panel>/` with the live values.
2. **browser** — in that tab, open the developer tools, Application ▸ Local storage of `hmi.sws.soligo.net`
   Correct if: there is no `sws.auth` key (the cloud token stays on `sws.soligo.net`).
3. **browser** — open `https://sws.soligo.net/screen/<panel>/`
   Correct if: the address changes to `https://hmi.sws.soligo.net/screen/<panel>/`, and the screen opens.
4. **browser** — open `https://hmi.sws.soligo.net/` and `https://hmi.sws.soligo.net/login`
   Correct if: both go to the same address on `https://sws.soligo.net`. The IDE never opens on the screen's host.
5. **phone** — the link `https://sws.soligo.net/open/<panel>#pagina=<id>`, then «Sign in with a user of the panel»
   with a user with «Remote access»
   Correct if: the screen opens on `hmi.sws.soligo.net`, on the page `<id>`, with that user.
6. **browser** — a tab of the screen left open more than 8 hours (or after the logout from the IDE), then reload
   Correct if: the page goes to `https://sws.soligo.net/open/<panel>`, which asks for the login and opens the screen
   again.

## Security ▸ The public paths in English, `/open/` and `/screen/` (cloud, phone and browser, 18-12-2026)

The link of a panel's screen is `/open/<panel>` and the remote screen is `/screen/<panel>/` (decision 15 of
18-12-2026, phase D8). The old `/apri/<panel>` and `/schermo/<panel>/` answer with a 308 to the new paths, so saved
links and printed QR codes still work. Inside the tunnel the gateway still asks the panel for `/schermo/…`, so a panel
of 2.28.0-dev.52 still works with the new gateway. Plan `2026-12-17-link-remoto-al-sinottico`. Use the copy of this
template, the test panel and the page `<id>` of the sections above.

⚠ Do not do these checks on a plant in service.

1. **cloud IDE** — the copy open, connected to the test panel; click «Viewer»
   Correct if: the new tab opens on `https://<gateway>/screen/<panel>/` (on `https://hmi.sws.soligo.net/screen/<panel>/`
   when the main session has turned the option on), with the live values.
2. **cloud IDE** — the page `<id>` open, «Copia link»
   Correct if: the link in clear is `https://<gateway>/open/<panel>#pagina=<id>`. The QR opens the same link.
3. **phone** — mobile data, no cloud session; open the old link `https://<gateway>/apri/<panel>#pagina=<id>`
   Correct if: the address changes to `https://<gateway>/open/<panel>#pagina=<id>`, the login opens, and after the
   login the screen opens on the page `<id>`. The `#pagina=` is not lost.
4. **browser** — with the screen of step 1 open, open `https://<gateway>/schermo/<panel>/` in a new tab of the same
   browser
   Correct if: the address changes to `https://<gateway>/screen/<panel>/`, and the screen opens with no new login.
5. **browser** — the developer tools, Network, on the request of step 4
   Correct if: the answer of `/schermo/<panel>/` is `308` with `Location: /screen/<panel>/` and
   `Cache-Control: no-store`. With the option of the screen's own host on, a `307` to `hmi.sws.soligo.net` comes
   first.
6. **browser** — `https://<gateway>/apri/<panel>?x=1`, Network
   Correct if: `308` with `Location: /open/<panel>?x=1`. The query is kept, and the address stays on the gateway.
7. **cloud IDE** — only with a second panel still on 2.28.0-dev.52 (skip it if there is none): click «Viewer» on that
   panel
   Correct if: the tab goes from `/screen/<panel>/` to `/schermo/<panel>/` and the screen works: live values, and a
   command on one of the two bool tags of `v_p39`. After that panel goes to dev.53, «Viewer» stays on
   `/screen/<panel>/`.

## Security ▸ The login page of the cloud at `/login` (cloud, browser and e-mail, 18-12-2026)

The login page of the cloud is `/login` (decision 16 of 18-12-2026, phase D9). Until that day it was `/accedi`. The
old address answers with a 308 to `/login` and keeps the query, so bookmarks and e-mails already sent still work. There
is no page in this template: it is a page of the site, not a function of the project. Use a private window, with no
cloud session.

⚠ Do not do these checks on a plant in service. Do not approve a real account only for step 5.

1. **browser** — open `https://<gateway>/`, click «Accedi» / «Log in»
   Correct if: the address is `https://<gateway>/login` and the login screen opens. The bottom of the home page says
   «The address to log in: https://<gateway>/login».
2. **browser** — open `https://<gateway>/accedi`, the developer tools on Network
   Correct if: the answer is `308` with `Location: /login` and `Cache-Control: no-store`, then the login opens on
   `https://<gateway>/login`.
3. **browser** — with the sign-up open on the gateway, open `https://<gateway>/accedi?registrati`
   Correct if: `308` with `Location: /login?registrati`, and the form «Crea un account» / «Create an account» opens.
4. **browser** — open an old QR link of a panel, `https://<gateway>/#pair=<code>`
   Correct if: the address goes to `https://<gateway>/login#pair=<code>` and the IDE reads the code, as before.
5. **e-mail** — only with a test account waiting for approval: approve it from the console
   Correct if: the e-mail «ClearHMI — your account is active» links `https://<gateway>/login`. An older e-mail with
   `/accedi` opens the same login.
6. **cloud IDE** — sign in, open a project, then «Chiudi progetto»; sign in again, then «Esci»
   Correct if: both times the address is `https://<gateway>/login`, not `/accedi` and not `/`.

## Pending checks ▸ Alarm inhibition (v_p37, web, LVGL and runtime log, 18-12-2026)

An alarm with `inhibit_tag` is **suppressed by design** (ISA-18.2) while its inhibit condition is true. An active
alarm returns to normal with no acknowledgement, and its history row closes as «Suppressed». The delays reset, and at
the end the alarm starts again from zero, only with a Good value. Plan
[`docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`](../../../docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md),
phases P4 and P5. Manual: [`docs/manual/07_alarms.md`](../../../docs/manual/07_alarms.md), «Inibizione».

The page has the ramp `p37.level` (0 to 100 in 180 s, so above 60 for 72 s), the button «Inhibit» on `p37.inhibit`
with its LED, the active alarms of the page (`p37_` only), and the history of each alarm. `p37_high` has no delay.
`p37_delayed` has `on_delay_s: 20`, on `p37.level_copy` (the same value). Keep «Inhibit» off between the checks.

1. **web and LVGL** — `o_p37_viewer`, `o_p37_hist_high`
   Wait until «Level» goes above 60. Do not acknowledge. Push «Inhibit».
   Correct if: «Level high» is in the list of active alarms before the push, and leaves it at once after the push,
   with no acknowledgement. The bell no longer counts it. In the history of `p37_high`, the last row has the time of
   the push: the web shows «Suppressed» in italic in «Cleared», and «Not needed» in «Acknowledged by». On the
   LVGL panel the State column says «Suppr.». The runtime log has the INFO line «alarm suppressed by design» with
   `alarm=p37_high`. No Telegram or email «returned to normal» goes out, if the project has notifications: the
   message is «suppressed by design» (check 8).
2. **web** — the same rows, after a reload of the page
   Correct if: the row is still «Suppressed». After a restart of the runtime it is still «Suppressed», and not
   «Interrupted».
3. **web and LVGL** — `o_p37_viewer`, with «Inhibit» on
   Wait until «Level» goes above 60 again.
   Correct if: no alarm of the page fires. Push «Inhibit» again (off) while «Level» is above 60: `p37_high` fires at
   once, with a new row in its history.
4. **web** — `o_p37_viewer`, `o_p37_hist_delayed`, a stopwatch
   Wait until «Level» goes above 60 (time 0). At 10 s push «Inhibit» (on), at 15 s push it again (off).
   Correct if: «Level high for 20 s» does **not** fire at 20 s. It fires at approximately 35 s, 20 s after the end of
   the inhibition. Before 18-12-2026 it fired at 20 s, with the delay that started before the inhibition.
5. **web and LVGL** — `o_p37_viewer`, acknowledged
   Wait until «Level high» is active, and acknowledge it. Push «Inhibit».
   Correct if: the alarm leaves the list. In the history the row has the acknowledgement (user and time) and the
   suppression.
6. **web and LVGL** — `o_p37_viewer`, returned to normal and not acknowledged
   Let «Level high» fire, do not acknowledge it, and wait until «Level» falls under 60 (the ramp starts again at 0).
   Then push «Inhibit».
   Correct if: the alarm stays in the list as «Cleared · Unacknowledged» on the web: the suppression does not hide an
   activation that came before it. «Acknowledge» removes it.
7. **MQTT, a copy of the project and a local broker** — the publication of an Uncertain value
   Start a broker on the PC (`mosquitto -p 1883`). In the copy, Communication → Protocols, add an MQTT source
   `p37_mqtt` to `127.0.0.1:1883`, with a publication on topic `sws/p37/state`, format JSON, tags `p37.level_u8` and
   `p37.level`. Save, and run `mosquitto_sub -t sws/p37/state -v`.
   Correct if: while «Level» is under 85 the message has `"level_u8"` with a number up to 255. Above 85 `p37.level_u8`
   saturates and is Uncertain: the message has `"level_u8":255`, not `null`. Before 18-12-2026 it was `null`. Delete
   the copy after the check.
8. **Telegram or email, a copy of the project with notifications** — the «suppressed by design» message
   (decision 4 of 18-12-2026)
   In the copy, Configuration → Project → Notifications: set Telegram (or SMTP and a project recipient), and in
   «What is notified, and where» tick «Alarm raised» and «Alarm cleared» on that channel. Save. Keep «Inhibit» off.
   Wait until «Level» goes above 60. Before 20 s, push «Inhibit».
   Correct if: the chat (or the mailbox) gets «🔴 ALARM ACTIVE» for `p37_high`, then, at the push, «⚪ SUPPRESSED BY
   DESIGN: alarm inhibited» with the line «Inhibited by: p37.inhibit». The e-mail subject starts with
   `[ClearHMI SUPPRESSED]`. No «🟢 CLEARED» message comes. `p37_delayed` sends nothing: it did not fire before the push.
   Push «Inhibit» again (off) while «Level» is above 60: a new «🔴 ALARM ACTIVE» comes for `p37_high`. If «Level»
   stays above 60 for 20 s more, `p37_delayed` sends its own. Acknowledge `p37_high` and wait until «Level» falls
   under 60: a «🟢 CLEARED» comes for it. Then push «Inhibit»: nothing comes, because the alarm was not
   active. Delete the copy after the check.

### Shelving as ISA-18.2 (v_p37, web, LVGL and runtime log, 18-12-2026)

Decision 8 of 18-12-2026, phase D4. A shelved alarm is normal with no acknowledgement, it does not notify, and the
engine still evaluates it. At the end (manual or by expiry) an alarm whose condition is still true fires again, with a
new history row. Manual: [`docs/manual/07_alarms.md`](../../../docs/manual/07_alarms.md), «Shelving: messa in
silenzio». The list `o_p37_viewer` has the 🔇 button (1 minute). The bell `o_p37_bell` (right of the LED) shelves
for the hours you write, 0 = no expiry, and lists the shelved alarms with «Unshelve». Keep «Inhibit» off.

Shelving needs the role Supervisor (decision 17 of 18-12-2026, phase D10, as the manual says in chapters 09 and 13).
For checks 9 to 15, log in on the web viewer as the Admin user of step 3 of «Before you start». Check 16 uses the
Operator user `op_lan` of the same step.

9. **web and LVGL** — `o_p37_viewer`, `o_p37_hist_high`, the runtime log
   Wait until «Level» goes above 60. Do not acknowledge. Push 🔇 on «Level high», write a reason, confirm.
   Correct if: «Level high» leaves the list at once, with no acknowledgement, on the web and on the LVGL panel. In
   the history of `p37_high`, the last row has the time of the shelve: the web shows «Shelved» in italic in
   «Cleared», and «Not needed» in «Acknowledged by». On the LVGL panel the State column says «Shelved» («Silenz.» in
   Italian). The runtime log has the INFO line «alarm shelved» with `alarm=p37_high`. The audit log (Admin) has
   `alarm.shelve` with your user and the reason.
10. **web** — `o_p37_bell`, while «Level high» is shelved
    Open the bell.
    Correct if: «Level high» is under «SHELVED (1)», with the reason and the time of the end. While «Level» is above
    60 the row says «Condition still true»; when «Level» falls under 60 it says «Condition cleared», with no reload.
11. **web and LVGL** — the expiry with the condition true (the core of the decision)
    Wait until «Level» goes above 60 and push 🔇 on «Level high» at once (1 minute; «Level» stays above 60 for 72 s).
    Correct if: after 1 minute «Level high» comes back in the list **by itself**, not acknowledged, with a new
    activation time. The history has two rows: «Shelved», and a new open row. The runtime log has «alarm shelve
    expired». Before 18-12-2026 nothing happened at the expiry.
12. **web** — the condition clears while shelved
    Let «Level high» fire, and shelve it with the bell for 1 h. Wait until «Level» falls under 60. Open the bell and
    push «Unshelve».
    Correct if: nothing fires, the list stays empty, and no new row is in the history. The bell no longer lists the
    alarm.
13. **web** — the delay starts from zero at the unshelve
    Wait until «Level» goes above 60 (time 0). At 20 s `p37_delayed` fires. Shelve it with the bell for 1 h, and push
    «Unshelve» at once (at approximately 25 s).
    Correct if: `p37_delayed` does **not** fire at the unshelve. It fires again approximately 20 s after the push, at
    approximately 45 s, with a new row in `o_p37_hist_delayed`.
14. **Telegram or email, the copy of check 8** — no message for a shelve, a new activation at the end
    Wait until «Level» goes above 60: «🔴 ALARM ACTIVE» comes for `p37_high`. Shelve it with the bell for 1 h.
    Correct if: no message comes at the shelve: no «🟢 CLEARED», no «⚪ SUPPRESSED BY DESIGN». Push «Unshelve» while
    «Level» is still above 60: a new «🔴 ALARM ACTIVE» comes. Shelve it again, wait until «Level» falls under 60,
    and push «Unshelve»: nothing comes. Delete the copy after the check.
15. **web, with the sound of the browser on** — `o_p37_bell`, «Silence» applies to one activation
    The bell sounds for `p37_high` only (Warning). Wait until «Level» goes above 60: the bell beeps. Push 🔊 in the
    bell: it stops. Shelve «Level high» with the bell for 1 h, and push «Unshelve» while «Level» is still above 60.
    Correct if: the new activation beeps again. Before 18-12-2026 «Silence» muted `p37_high` until the page
    reloaded.
16. **web** — an Operator does not shelve (decision 17 of 18-12-2026)
    As the Admin user, shelve «Level high» with the bell for 1 h while «Level» is above 60. Log out, and log in as
    `op_lan` (Operator). Wait 20 s with «Level» above 60: `p37_delayed` fires and shows in `o_p37_viewer`.
    Correct if: `o_p37_viewer` has no 🔇 on any row, and «ACK» works. The bell has no 🔧 on the active alarms. Under
    «SHELVED (1)» the bell lists «Level high», with the reason and the state of the condition, but has no
    «Unshelve». Before 18-12-2026 an Operator could shelve. Log in as the Admin user again and push «Unshelve».
    On the remote screen (section «Remote link» of `v_p39`), open `v_p37`. The Developer of the company is an
    Operator: the same as `op_lan`. The Administrator of the company is Admin and has 🔇.

## Known defects found while preparing the template

These are defects of the product, not of the template. The pages show them, and the checks above tell what you see
today.

**Pipes ▸ Stroke width (v_p1, B1, scaled faceplates)**

1. **web** — The ends of the flat pipe (arrow, dot, flange) increase with the fit and with the zoom.
   `SvgCanvas.tsx:4801-4830` uses a `<marker>` with `markerUnits=strokeWidth` (the default) and `mSz = max(4, sw)`,
   with `sw` already divided by the factor. With `sw` 5: 41.7 px in the fit 0.6, 20 px in the fit 1.5 and in the zoom
   2, against 25 px on LVGL.
   **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): the marker is in user space, 25 px in each box.
2. **web** — The outline of the 2.5D pipe increases with the fit and with the zoom. `SvgCanvas.tsx:4747` passes
   `outline_width ?? 1` without the factor; `stiliTubo.ts:173` draws the outline as `w + 2*contorno`. In `fp_zoom`:
   16 px, against 14 px on LVGL.
   **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): `svgTubo` multiplies the outline by `px`.
3. **web** — The flow in the fit and in the zoom: the dashes `"6 14"`, the shift of 20 of the animation and the
   minimum of 2 of the stripe are in user units (`SvgCanvas.tsx:4885-4890`). In `fp_zoom`: 12/28 px, two times the
   speed, stripe of 4 px; LVGL keeps 6/14 px (`tubo.rs:124-127`). The same applies to `stroke_dasharray` of a pipe or
   of a polyline in a scaled faceplate. LVGL `render_line` does not read `stroke_dasharray`.
   **Fixed on the web** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): dashes, shift and stripe are in pixels
   (`--flow-px` in the keyframes, `scaledDash`). Still open: LVGL `render_line` does not read `stroke_dasharray`.
4. **web and LVGL (parity)** — A pipe without `stroke_width` in a scaled faceplate: the web draws it at 8 × factor px
   (`trueStrokeChild` skips it), LVGL `render_pipe` at 8 px without scale. The page does not show it.
   **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): the web draws 8 px too. A line or a polyline
   without `stroke_width` is 2 px on both engines.
5. **web** — The outline of the older style `tube` (`outerSw = sw + 2`) and the minimum of the 2.5D arrow
   (`max(w, 6)`) increase with the factor. Out of the scope of the page.
   **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): the two measures are in pixels.

**Pipes ▸ Points and segments (v_p2, B2)**

6. **IDE** — The «+» on an orthogonal or diagonal pipe changes nothing that you can see. `insertMidpoint` writes an
   aligned point; `editablePipePoints` makes the handles again from the path, and the path removes that point. At the
   next touch of a yellow handle (`SvgCanvas.tsx` ~2834, `if (!samePoints(scritti, pts)) onMove(...)`), the visible
   points overwrite the written points. The «+» also adds an Undo step that changes nothing.
   **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): the handles also show the written points on a
   straight run of the route (`editablePipePath`).
7. **IDE** — `visiblePoints` (`pathEditing.ts`) removes the corner of the exit segment and marks as `dritto` the
   segment that stays. On `o_valve_pump` the grab line is oblique, the drag makes an oblique pipe, and the first touch
   writes `dritto: true` in the file.
   **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): next to a left-out exit corner the segment starts
   at the corner. It is not `dritto`, and its grab line is that segment (`segmentGuide`). The drag moves the corner
   too.
8. **IDE** — `insertMidpoint` (`pathEditing.ts`) does not copy `dritto` to the new point. The «+» on a `dritto`
   oblique segment makes an L elbow in the first half.
   **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): the new point takes `dritto` from the end of its
   segment.
9. **IDE (probable)** — On `o_ortho`, «Togli il punto» / «Remove the point» on the written point (480,290) gives a
   path that goes back on itself: (610,175) → (610,290) → (610,175).
   **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): `removeRoutedPoint` also removes the inner point
   where the new route goes back on itself.
10. **IDE** (not in the checklist) — On `o_pump_out`, a drag of the horizontal segment below the end of the exit
    segment (y 634) makes a U turn on the port. A drag to the left of the vertical segment near the pump makes a
    tooth.
    **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): a point next to a joined end stays at the end of the
    exit segment or farther, and a segment on a joined port does not move.
11. **LVGL** — `render_pipe` refuses `routing: bezier` («routing 'bezier' non supportato da LVGL»). The validator
    gives no warning for an LVGL target.
    **Fixed** on 03-12-2026 (branch `fix/pipes-collaudo-defects`): with an LVGL target, the validator gives a warning
    for each `bezier` pipe, on a page and in a faceplate. The panel still does not draw it. Test
    `a_bezier_pipe_gets_a_warning_on_lvgl`.
12. **LVGL (to compare with the web)** — In the snapshot, the segment of `o_side` that goes down (metal, straight) has
    a darker body, with only one light band, different from the segment that goes up. Before you call it a defect,
    compare it with the web.

**Pipes ▸ Values on the pipe (v_p3, B3)**

13. **LVGL** — `scala_figlio` (`lvgl_render.rs` ~17965) does not scale `pipe_labels[].font_size` or `.offset`. The
    web scales all the faceplate. `o_p3_fp_fit` and `o_p3_fp_zoom` show it.
    **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): `scala_figlio` (LVGL) and `stretchChild` (web)
    multiply size and offset of each label by the smaller factor, with the defaults 12 px and 10 px. The web stretch
    changes too: before, only the size taken from the pipe followed the factor.
14. **LVGL** — A label of a child of a faceplate, with a tag and without a format, has no unit and no decimals on the
    panel. `applica_predefiniti_tag` runs only on the objects of the page (`synoptic.rs:925`, `router.rs:9160`), and
    at that time the tag is still `{flow}`; then `testo_etichetta_tubo` calls `testo_dal_tag(v, None, None)`.
    **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): the server writes `child_tag_defaults` on each
    instance (`predefiniti_dei_figli`, after the substitution of the parameters). LVGL completes the labels of a pipe
    child with them. A written format, unit or decimals wins.

**Pipes ▸ Branches (v_p4, B4)**

15. **web** — A branch on a pipe whose anchor moves with `motion_tag` does not follow the pipe. `ancoreInMoto`
    (`editor/src/canvas/motoVivo.ts:50`) examines only the direct `from_obj_id`/`to_obj_id`; `useSegueIlMoto`
    (`SvgCanvas.tsx:4013`) draws again only `p4_main_m`, not `p4_br_m1`. The defect is there also with the tag
    already at 100 when the page opens. LVGL is correct (it follows the chain with `ANCORE_TUBO`). The images are in
    `tmp/pl-p4/` (`bottom-web.png`, `v1-web.png`, `bottom-lvgl.png`).
    **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): `ancoreInMoto` follows the chain of the pipes, each
    object once, as LVGL does. The branch draws again at each frame while the ball moves.

**Tags ▸ Leaves of an instance (v_p5, C1-C3)**

16. **IDE** — The badge △ of the warnings does not update after an import of the CSV. `RilieviProgetto` updates only
    when `nomeProgetto` changes or after `saveAll`.
    **Fixed** on 03-12-2026 (branch `fix/pipes-collaudo-defects`): after an import, the Tags tab asks for the warnings
    again (`aggiornaRilievi`). Test `importCsvRilievi.test.tsx`.

**Pending checks ▸ Symbols and quality (v_p6)**

17. **web and LVGL** — A setpoint on a tag that is declared and never written shows «Current: 0.0» and 0 in the
    field, not «—» and the empty field. The runtime seeds the tag with 0.0, quality Uncertain and ts 0
    (`tag.rs:499`). The setpoint does not treat it as a missing value: `SvgCanvas.tsx` ~5618
    (`tv ? Number(tv.value)`) and `lvgl_render.rs` ~12059 (`lookup(tags, &obj.tag)`). The other objects filter it
    (`SvgCanvas.tsx` 5218, 5559, 6132; `lvgl_render.rs` 5935, 8595). It is a value never received, shown as good.
    `o_p6_sp_never` shows it (`v_p6`, check 18).
    **Fixed** on 02-12-2026 (branch `fix/pipes-collaudo-defects`): the two engines treat «never received» as no value.
18. **IDE** — The id field of a saved tag stays writable and does not change the references (`TagsTab.tsx:604`). The
    procedure that operates is ✎ «Rinomina ovunque» / «Rename everywhere» (`v_p6`, check 28).
    **Fixed** on 03-12-2026 (branch `fix/pipes-collaudo-defects`): on a row that comes from the disk, the id field is
    read-only, and its tooltip tells you to use ✎. A new row stays writable, also when it gets the id of a saved tag.
    Test `idTagSalvato.test.tsx`.

## Questions for the maintainer

1. **Side «right» on an oblique «/» segment.** On a steep segment that goes up to the right, the normal points up and
   to the left. With the side `right`, the text starts at that point and goes to the right, thus it goes across the
   pipe (`o_p3_steep_up`). On «\» the text starts on the right of the pipe. The two engines are twins
   (`pipeLabels.ts:58`, `tubazioni.rs:325`). Is this the intended behaviour?
2. **The older field `label` of the pipe.** A pipe that has only `label` has no field in the IDE to change it. The
   «+» hides it, and the text stays in the YAML. Is this correct, or does `label` become the first entry of
   `pipe_labels`?
3. **`decimals` and `unit` written in a label.** These are keys that the server fills, and the two engines use them.
   The schema (`synoptic_schema.rs`) does not list them, and the editor has no field. `v_p3` does not use them any
   more. Are they a supported field?
4. **A binding that moves an instance of a faceplate.** Today the instance moves, but the branch joined to its pipe
   stays where the instance is written (`v_p4`, check 19). Is this correct?
5. **Bezier on LVGL.** The panel does not draw `routing: bezier`, and the validator gives no warning for an LVGL
   target. Does a warning of the validator become a seed?
   **Answered** on 03-12-2026: the warning is done (defect 11). To draw the bezier on the panel is a different work.
6. **A child pipe joined to a sibling in the faceplate.** In a faceplate, no engine joins a child to a different
   child: the web passes the objects of the page as anchors (`SvgCanvas.tsx:7380-7400`, `faceplateChildren.ts`), and
   LVGL `render_faceplate` skips the loop of the anchors (`lvgl_render.rs:18090-18120` and `18580-18640`). Thus
   today the rule «the diameter of the port follows the scale» does not apply in a faceplate. Is it necessary?
7. **A text without a format on a leaf.** A text widget without a format shows the raw value
   (`formatValue(value, "{value}")`, `SvgCanvas.tsx:521`), not the decimals and the unit of the member. Only the pipe
   labels without a format use `formatFromTag` (phase B3). Thus you cannot check on the panel the common format
   function of C1 (point 3). Must the text use the decimals and the unit of the tag?
8. **A fourth case for the history.** The case «root off, map with only `false` entries» is missing. It needs a fourth
   pump (a fourth faceplate, 300 px high), and `v_p5` has no space. Pumps `p5_pump1` and `p5_pump2` already check the
   rule of C2 (the choice of the instance wins in the two directions). Do we add it?
9. **The setpoint never written.** Defect 17 shows a value never received as good. Does the rule «an anomaly that
   spoils the use goes first» apply? **Answered** on 02-12-2026: yes, it was the first defect fixed.
