# CleanMyMac UI inventory

Reference: CleanMyMac 5 (MacPaw Store / Setapp UI described in MacPaw's current support material). Screen labels and available features vary by edition. This is a screen and CTA map, not a claim that CleanCraft implements every action.

## Main navigation

| Screen | Visible purpose | Primary CTA / next step |
| --- | --- | --- |
| Smart Care | Overview for quick cleanup, protection, performance, app updates and clutter checks | `Scan` → results → review task tiles → `Run` |
| Cleanup | Review system junk, attachments and trash | `Scan` → summary → category `Review` / `Review All Files` → `Clean Up` |
| Protection | Malware scan and threat review | `Scan` → summary → review threats → `Remove` |
| Performance | Maintenance tasks, login items and background items | `Scan` → summary → `View All Tasks` or tile `Review` → `Run` / remove selected items |
| Applications | App updates, uninstall, leftovers and installers | `Scan` → `Manage My Applications` → select app → `Uninstall` or update action |
| My Clutter | Large and old files, duplicates, similar images and Downloads | Choose scan location → `Scan` → `Review` / `Review All Files` → select → `Remove` |
| Space Lens | Bubble map of storage by folder and file size | Choose volume/folder → `Scan` → inspect map → `Review and Remove` → confirm `Remove` |
| Cloud Cleanup | Connected cloud storage and local synced copies | `Connect to …` → `Scan` → `Review & Remove` or `Review & Unsync` |
| My Tools | Searchable collection of individual tools | Search or select a tool card; open its owning feature |
| My Activity | History, reclaimed space, health and recommendations | Review activity or follow a recommendation |

## Shared screen states

- **Start:** module title, short explanation, optional scan settings or location selector, one prominent `Scan` CTA.
- **Scanning:** progress/status and `Stop`; no cleanup confirmation yet.
- **Summary:** totals plus category/task tiles; `Review` opens a focused list, `Review All Files` opens the complete inventory.
- **Review:** selectable rows, grouping/filter controls, item details and a bottom action bar. The action label depends on the module (`Clean Up`, `Remove`, `Uninstall`, or `Unsync`).
- **Confirmation:** destructive actions explain the selection and provide a final cancel/continue choice.
- **Complete:** amount recovered or tasks completed, with a way to return or scan again.
- **Empty/error/permission:** explain the state and offer only the next valid action (for example, rescan or open the required system setting).

## CTA catalog

`Scan`, `Stop`, `Start Over`, `Configure Scan`, `Review`, `Review All Files`, `View All Tasks`, `Manage My Applications`, `Run`, `Clean Up`, `Remove`, `Review and Remove`, `Review & Remove`, `Review & Unsync`, `Uninstall`, `Connect to [cloud service]`, `Select All`, `Show in Finder`, `Preview`, `Get item details`, and `Close`.

## Raised CTA material

The installed 5.7.7 bundle contains a dedicated `CMM5UbiquitousButton` asset catalog and Metal library. The catalog has `auroraColorSmartCare`, `auroraColorJunk`, `auroraColorProtection`, `auroraColorPerformance`, `auroraColorApplications`, `auroraColorClutter`, `auroraColorSpaceLens`, `auroraColorToolbox`, `auroraColorRestore`, `auroraBottomLimiter`, `auroraRadialLimiter`, `clipMask`, and `noiseTexture`. This shows that the 3D primary control is rendered as a shader/material treatment with masks and noise, rather than as one flat PNG. CleanCraft now uses a layered radial scan disc and a raised gradient pill for cleanup confirmation actions; it does not ship MacPaw's proprietary Metal resources.

## CleanCraft mapping

CleanCraft currently implements the Cleanup scan and its selectable item list. Other sidebar modules remain `soon` and have no feature CTA. The Smart Care visual shell can host the current scan, but it does not imply that protection, performance, app management, clutter, storage-map, or cloud actions are implemented.

## Sources

- [Smart Care flow and results](https://macpaw.com/support/cleanmymac/knowledgebase/smart-care)
- [System Junk scan and summary](https://macpaw.com/support/cleanmymac/knowledgebase/system-junk)
- [Protection malware scan](https://macpaw.com/support/cleanmymac/knowledgebase/malware-removal)
- [Performance maintenance tasks](https://macpaw.com/support/cleanmymac/knowledgebase/maintenance-tasks)
- [Applications module and uninstall flow](https://macpaw.com/support/cleanmymac/knowledgebase/uninstall-cleanmymac)
- [My Clutter duplicate scan](https://macpaw.com/support/cleanmymac/knowledgebase/duplicate-files)
- [Space Lens start and scan flow](https://macpaw.com/support/cleanmymac/knowledgebase/space-lens)
- [Cloud Cleanup results and actions](https://macpaw.com/support/cleanmymac/knowledgebase/cloud-cleanup-scan-summary)
- [My Tools catalog](https://macpaw.com/support/cleanmymac/knowledgebase/my-tools)
- [My Activity overview](https://macpaw.com/news/my-activity-cleanmymac)
