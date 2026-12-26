# CLAUDE.md

## Formato de los commits

Es el mismo de [PlateUNLP](https://github.com/midusi/PlateUNLP):

```
<feat|fix>: [ID-XXX] <emoji> <descripción breve>
```

- `XXX` es el número del issue de GitHub. Si no hay issue, se omite `[ID-XXX]`.
- El emoji es un gitmoji, como carácter (✨) o como código (`:sparkles:`).
- La descripción va en español.
- Commits chicos y de un solo propósito: si mezcla cambios sin relación, se separa.

Ejemplos:

```
feat: [ID-12] ✨ Agregar casillas de primera y segunda vez
fix: [ID-15] 🐛 Ligar ya no cambia la altura de la nota siguiente
feat: 📝 Documentar el formato de los commits
```

Los commits hechos con Claude terminan con:

```
Co-Authored-By: Claude <noreply@anthropic.com>
```
