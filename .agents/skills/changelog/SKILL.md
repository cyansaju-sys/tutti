---
name: changelog
description: Anotar en el CHANGELOG (español e inglés) un cambio que ve quien usa Tutti.
---

# Anotar un cambio visible

Solo si el usuario lo nota. Va en **`CHANGELOG.md` y `CHANGELOG.en.md`**, en la sección de la versión siguiente (`## Nombre edicion (x.y.z)`, el nombre es opcional; mira la más reciente como modelo).

- Frases para quien usa la app, no para quien programa: `- **Título corto:** qué puede hacer ahora.`
- Agrúpalas bajo un `###` de la zona (por ejemplo `### Tutti Code`).
- Las dos versiones dicen lo mismo. `src/functions/system/changelog.rs` las incluye en el binario y las muestra una vez tras actualizar.
- Si cambia lo que cuenta el `README.md`, actualízalo también.
