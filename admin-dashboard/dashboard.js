const links = document.querySelectorAll("[data-nav]");
function markSection() {
    const target = location.hash || "#overview";
    for (const link of links) {
        if (link.hash === target) {
            link.setAttribute("aria-current", "location");
        } else {
            link.removeAttribute("aria-current");
        }
    }
}
window.addEventListener("hashchange", markSection);
markSection();
