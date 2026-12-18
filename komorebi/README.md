# komorebi: 58/42 split (optional)

With two windows side by side, a 50/50 split leaves Claude Code just under the
110 columns it needs to dock the side panel. Giving workspace I a 58/42 split
fixes that. The window that is already open gets the 58% side, so open Claude
Code first.

In `%USERPROFILE%\komorebi.json`, add `layout_options` to the workspace:

```json
{ "name": "I", "layout": "BSP", "layout_options": { "column_ratios": [0.58] } }
```

Then reload komorebi:

```powershell
komorebic check
komorebic reload-configuration
```

Use a single value. `[0.58, null, null, null, null]` is rejected
("invalid type: null, expected f32").
