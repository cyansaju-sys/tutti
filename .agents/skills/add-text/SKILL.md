---
name: add-text
description: Añadir o cambiar un texto visible de la interfaz de Tutti (i18n en español e inglés).
---

# Añadir un texto de interfaz

Ningún texto visible va escrito en el código.

1. Elige una clave que siga el prefijo de su zona (`settings.`, `tutti.`, `fs.`…). Busca antes en `src/i18n/locales/es.json` por si ya existe.
2. Añádela en **`src/i18n/locales/es.json` y `en.json`** con las mismas variables `{nombre}`.
3. Úsala: `t("clave")` o `tv("clave", &[("nombre", valor)])` (`use crate::i18n::{t, tv};`).
4. `cargo test`: la prueba de `tests/i18n/` falla si falta en uno de los dos idiomas o si las variables no coinciden.

Los comentarios y la documentación van en español; los identificadores, en inglés.
