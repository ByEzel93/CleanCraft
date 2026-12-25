# Mechanics

Read from the program's code (Ghidra was not available, so the built-in decompiler and a disassembler were used) or measured on its window. The code in `buton3d/` is written from this sheet.

| Value | Setting | Where from |
|---|---|---|
| round diameter | 96 pt | screenshot, 192 px at 2x |
| light area side | 256 pt | window list of the running program |
| rim width | 2 pt | screenshot, 4 px at 2x |
| hover scale | 1.08 x | UbiquitousButtonUI 0xb294 |
| press scale | 0.92 x | UbiquitousButtonUI 0xb294 |
| move duration | 0.4 s | UbiquitousButtonUI 0x88cc |
| move curve | 0.2, 0, -0.2, 1 bezier | UbiquitousButtonUI 0x88cc |
| centre darkening | 0.5 alpha | UbiquitousButtonUI 0xca98 |
| idle overlay black | 0.2 alpha | UbiquitousButtonUI 0xb364 |
| hover overlay white | 0.1 alpha | UbiquitousButtonUI 0xb364 |
| pressed overlay black | 0.3 alpha | UbiquitousButtonUI 0xb364 |
| disabled overlay black | 0.4 alpha | UbiquitousButtonUI 0xba24 |
| progress width at 0 | 6 pt | UbiquitousButtonUI 0x8c48, 0x14e08 |
| progress width at 1 | 20 pt | UbiquitousButtonUI 0x8c48, 0x14e08 |
| progress start angle | -90 deg | UbiquitousButtonUI 0xa09c |
| fan light stops | 0.5:0 0.67:0.3 0.84:0.58 1:1  | UbiquitousButtonUI 0x18c30 |
| light speed | 0.5 per s | UbiquitousButtonUI 0x1ca34 |
| label size | 18 pt | UbiquitousButtonUI 0x333c |
| page title size | 42 pt | picture of the page, 2x |
| page subtitle size | 18 pt | picture of the page, 2x |
| subtitle line pitch | 24 pt | picture of the page, 2x |
| title to subtitle | 52 pt | picture of the page, 2x |
| last subtitle line to first feature | 67 pt | picture of the page, 2x |
| feature pitch | 52 pt | picture of the page, 2x |
| feature to control | 86 pt | picture of the page, 2x |
| text column left | 728 pt | picture of the page, 2x |
| text block centre | 342 pt | picture of the page, 2x |
| big shape centre | 490, 344 pt | picture of the page, 2x |
| big shape size | 313 x 275 pt | picture of the page, 2x |
| picker size | 252 x 43 pt | picture of the page, 2x |
| account row size | 400 x 56 pt | picture of the page, 2x |
| tool card size | 273 x 241 pt | picture of the page, 2x |
| tool card gap | 16 pt | picture of the page, 2x |
| tool card corner | 16 pt | ToolboxModule 0x1d1f8 |
| tool button corner | 8 pt | ToolboxModule 0x21b50 |
| new tag corner | 6 pt | ToolboxModule 0x1b14c |
| search box corner | 12 pt | ToolboxModule 0x359e0 |
| search box | 260 x 38 pt | picture of the page, 2x |
| page fade | 0.25 s | ModuleUI 0x39cc |
| result list corner | 28 pt | ModuleUI 0xee04, 0x13000 |
| result list gap | 12 pt | ModuleUI 0xee04 |
| row ring width | 3 pt | ModuleUI 0x293ac |
| row ring radius | 8.5 pt | ModuleUI 0x293ac |
| row ring size | 20 pt | ModuleUI 0x293ac |
| map open duration | 0.49 s | SpaceLensUI 0x8154 |
| activity card corner | 16 pt | StatisticsDashboardUI 0x18208 |
| activity bars duration | 1.2 s | StatisticsDashboardUI 0x145f8 |
| list panel corner | 16 pt | DataManagerUI 0x3dd0 |
| background turn period | 20 s | six pictures of one page, 4 s apart |
| still light radius | 190 pt | picture of the page, 2x |
| page colours | 9 x 6 grid per section  | picture of the page, 2x |
| round button centre above the bottom edge | 16 pt | window list of the running program |
| top light strength | 0.65 mix | estimated |
| fan light opacity | 0.35 alpha | estimated |
| light opacity | 0.62 alpha | estimated |
| hover brightening | 1.06 x | estimated |
| tile size | 28 pt | estimated |
| tile corner | 8 pt | estimated |
| sidebar row | 220 x 50 pt | estimated |
| pill height | 40 pt | estimated |
| glass size | 32 pt | estimated |
| review panel corner used | 20 pt | estimated |
| result card grid | 884 pt wide, 1 to 3 columns  | estimated |
| result title size | 30 pt | estimated |
| scan title size | 32 pt | estimated |
| review row height | 44 pt | estimated |
| review columns | 272 + 612 pt | estimated |
| map largest circles | 12  | estimated |
| map smallest radius | 0.17 x largest | estimated |
| activity card layout | 2 x 2  | estimated |
| round button centre from the bottom, inside the window (full screen only) | 66 pt | estimated |
| scan float | 5 pt | estimated |
| VIOLET body | #9E00CE  | SmartCareModule 0x1f1b8 |
| VIOLET rim | #EBD1F6  | SmartCareModule 0x1f1b8 |
| VIOLET accent | #D797FE  | SmartCareModule 0x1f1b8 |
| GREEN body | #397333  | JunkCleanupModule 0x2bd8 |
| GREEN rim | #D6E7D2  | JunkCleanupModule 0x2bd8 |
| GREEN accent | #C1FF8B  | JunkCleanupModule 0x2bd8 |
| MAGENTA body | #AC097B  | ProtectionModule 0x2e5c |
| MAGENTA rim | #EDC6E7  | ProtectionModule 0x2e5c |
| MAGENTA accent | #FF55C6  | ProtectionModule 0x2e5c |
| ORANGE body | #BF5D09  | PerformanceModule 0x2590 |
| ORANGE rim | #F1D9B4  | PerformanceModule 0x2590 |
| ORANGE accent | #FFC455  | PerformanceModule 0x2590 |
| BLUE body | #0078CE  | ApplicationsModule 0x2db4 |
| BLUE rim | #C8E7F9  | ApplicationsModule 0x2db4 |
| BLUE accent | #55B8FF  | ApplicationsModule 0x2db4 |
| TEAL body | #178486  | OrganizeModule 0x2e54 |
| TEAL rim | #CBECED  | OrganizeModule 0x2e54 |
| TEAL accent | #97FEF2  | estimated |
| INDIGO body | #4300CA  | SpaceLensModule 0x4134 |
| INDIGO rim | #B7B9FA  | SpaceLensModule 0x4134 |
| INDIGO accent | #C5A4FF  | estimated |
| SKY body | #0078CE  | CloudStorageModule 0xad3bc |
| SKY rim | #C8E7F9  | CloudStorageModule 0xad3bc |
| SKY accent | #8692FF  | estimated |
| PLUM body | #3D345D  | ToolboxModule 0x4526c |
| PLUM rim | #F0D0F8  | ToolboxModule 0x4526c |
| PLUM accent | #D797FE  | ToolboxModule 0x4526c |

## Notes

- The code uses the 0.2 / 0.1 / 0.3 overlays per state; the resting look already includes the 0.2. The pressed state replaces it with 0.3. The hover state is eased to stay readable (estimated).
- Progress width = 6 + 14 * progress, round ends, clockwise from the top.
- Body colour at the top edge is the tint lifted by an overlay with white. The layer behind it was not identified; the strength was fitted to the violet button's pixels.
- The light behind the button is my own drifting pattern. Its colours are averages of the original's palettes; the match of SKY to the grey palette is a guess.
- The resting button of all eight sections was compared with pictures of the original: the mean difference is 4 to 8 out of 255 per channel. The running, disabled and pressed looks still come from the code only.

## Pages

- Start pages, the tools page and the sidebar were measured on pictures of the original. The original was only opened page by page; nothing was scanned or removed.
- Scan, results, review, cleaning, finished and empty screens, the disk map and the activity page were never seen running. Their content and order follow the program's texts, their corners, gaps, ring sizes and durations follow the code where listed, and the arrangement is my own estimate.
- As in the original, the round button hangs over the bottom edge in its own 256 x 256 pt see-through window attached to the main one: its centre is 16 pt above the edge, so 32 of its 96 pt are outside. In full screen it stays inside, 66 pt above the edge (our choice, not checked in the original).
- The big shapes keep each section's outline, but the symbols are redrawn and neutral. The original's seasonal picture on the first page is not copied.
- The activity numbers, file names and accounts are invented samples.
- Icons, tile shading, sidebar glass, pill and glass button were measured or estimated from the window picture and redrawn.
