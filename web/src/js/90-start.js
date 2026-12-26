/* Startup. */
window.onpopstate = function () { RF.render(); };

/* Focus rings only for keyboard users; on touch they would stick to tapped buttons. */
document.addEventListener('keydown', function (e) {
  if (e.keyCode === 9) { document.documentElement.className = 'keys'; }
  if (e.keyCode === 191 && !/INPUT|TEXTAREA|SELECT/.test(document.activeElement.tagName)) {
    e.preventDefault();
    RF.searchBox.focus();
  }
}, false);
document.addEventListener('touchstart', function () { document.documentElement.className = ''; }, false);

RF.loadSettings(function () { RF.loadPeople(function () { RF.render(); }); });
