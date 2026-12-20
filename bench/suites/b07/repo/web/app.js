import { addBook, listBooks } from "./api.js";

// Builds an element with text children only (never innerHTML with data).
function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v);
  }
  for (const child of children) {
    node.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return node;
}

function showStatus(text) {
  document.getElementById("status").textContent = text;
}

function bookItem(book) {
  const meta = book.year === null ? book.author : `${book.author}, ${book.year}`;
  return el("li", { "data-id": book.id }, el("strong", {}, book.title), el("span", { class: "meta" }, meta));
}

async function render() {
  const list = document.getElementById("books");
  const books = await listBooks();
  list.replaceChildren(...books.map(bookItem));
}

document.getElementById("add").addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.target;
  const year = form.year.value === "" ? null : Number(form.year.value);
  try {
    await addBook(form.title.value, form.author.value, year);
    form.reset();
    showStatus("");
    await render();
  } catch (err) {
    showStatus(err.message);
  }
});

render().catch((err) => showStatus(err.message));
