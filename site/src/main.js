import "./site.css";

// The home page's filter. Accents don't count: "cote" finds Côte d'Ivoire.
const input = document.getElementById("filter");
if (input) {
  const items = [...document.querySelectorAll("#places li")];
  const plain = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  input.addEventListener("input", () => {
    const wanted = plain(input.value.trim());
    let shown = 0;
    for (const item of items) {
      item.hidden = !plain(item.querySelector("a").textContent).includes(wanted);
      if (!item.hidden) shown++;
    }
    document.getElementById("none").hidden = shown > 0;
  });
}
