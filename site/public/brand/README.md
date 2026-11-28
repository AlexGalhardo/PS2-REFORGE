# Brand assets

The REFORGEON logo, made by `site/scripts/brand-assets.py` (standard library only) from the two versions the owner picked:

- `logo-light.png`: black, for light backgrounds.
- `logo-dark.png`: white, for dark backgrounds.

Both are cut to the same box and have the same size. The script clears the faint stray pixels around the shapes and does not move an edge. It also writes larger copies to `docs/assets/brand/` for the README.

```bash
python -I site/scripts/brand-assets.py <black-logo.png> <white-logo.png> .
```

The icons show the same chip and anvil and did not change: `favicon-32.png`, `favicon-48.png` and `apple-touch-icon.png` here, and `icon-512.png` in `docs/assets/brand/`. The script does not write them.
