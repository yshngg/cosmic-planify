# Translation Guide

Cosmic Planify uses gettext `.po` catalogs maintained in this repository.
Translator credits are preserved in the catalog headers. Cosmic Planify loads
`po/<locale>.po` at runtime (for example through `COSMIC_PLANIFY_PO_DIR` or
the installed `share/cosmic-planify/po` directory).

## Contributing translations

1. Choose a language code matching an existing file such as `es.po` or
   `zh_Hant.po`.
2. Edit the `.po` file with a text editor or Poedit.
3. Keep the `msgid` strings unchanged and update the corresponding `msgstr`.
4. Submit the changes through a pull request.

The application domain is `io.github.yshngg.cosmic-planify`, and the new
catalog format uses UTF-8. Strings whose `msgstr` is empty fall back to the
English `msgid`.

## Syncing new source strings

After adding or changing UI strings in the Rust sources, run:

```sh
perl scripts/sync_po.pl
```

This regenerates `po/cosmic-planify.pot` from `tr()` keys and appends missing
entries with empty `msgstr` values to every existing `.po` catalog while
preserving existing translations.
