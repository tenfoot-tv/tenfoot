(() => {
  'use strict';

  // With either script missing, normal image and fragment links still work.
  if (typeof Page === 'undefined' || typeof HOMES === 'undefined') return;
  const root = document.documentElement;
  root.classList.add('enhanced');

  const strip = $('.strip');
  const choices = $$('[data-home]', strip);
  const room = $('.room');
  const picture = $('#picture');
  const screen = $('img', picture);
  const tuner = $('.tuner');
  const station = $('.station');
  const tour = $('.showcase');
  const links = $$('nav a', tour);
  const panels = $$('figure', tour);
  let current = 0;

  function localClick(e) {
    return !e.button && !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey;
  }

  // Scroll just the thumbnail track. Centering a thumbnail on the page
  // would take the TV out of view as the remote moves along the row.
  function reveal(item) {
    const bounds = strip.getBoundingClientRect();
    const rect = item.getBoundingClientRect();
    const margin = parseFloat(getComputedStyle(strip).paddingLeft);
    const offset = rect.left < bounds.left + margin - 1
      ? rect.left - bounds.left - margin
      : Math.max(0, rect.right - bounds.right + margin);
    if (Math.abs(offset) > 1) {
      strip.scrollBy({ left: offset, behavior: 'instant' });
    }
  }

  // kit.js normally centers one control. Keep related controls in the same
  // place while browsing a group, including when the next press comes quickly.
  function fit(first, last, smooth = false) {
    const a = first.getBoundingClientRect();
    const b = last.getBoundingClientRect();
    const top = Math.min(a.top, b.top) - 12;
    const bottom = Math.max(a.bottom, b.bottom) + 12;
    if (bottom - top > innerHeight) return false;
    const delta = Math.min(top, 0) || Math.max(0, bottom - innerHeight);
    scrollBy({ top: delta, behavior: delta && smooth && !calm.matches ? 'smooth' : 'instant' });
    return true;
  }

  function keepPreviewInView(control, smooth) {
    // On a phone the arrows sit above the strip. Using them shouldn't pull
    // the page down to reveal thumbnails the visitor hasn't touched.
    const end = strip.contains(control) ? strip : control;
    if (!fit(picture, end, smooth)) fit(control, control, smooth);
  }

  // The old picture lies on top of the new one and fades away.
  function fadeFrom(old, target, box) {
    $('.outgoing', box)?.remove();
    if (calm.matches || !old.naturalWidth) return;
    const copy = old.cloneNode();
    copy.removeAttribute('id');
    copy.removeAttribute('loading');
    copy.className = 'outgoing';
    copy.alt = '';
    if (box !== picture) copy.style.height = target.offsetHeight + 'px';
    box.append(copy);
    copy.addEventListener('transitionend', () => copy.remove(), { once: true });
    requestAnimationFrame(() => requestAnimationFrame(() => copy.classList.add('retire')));
    setTimeout(() => copy.remove(), 500);
  }

  // The new color grows out from behind the TV while the old one dims.
  function light(id) {
    const glow = document.createElement('div');
    glow.className = 'glow';
    glow.dataset.scene = id;
    for (const [age, old] of $$('.glow', room).entries()) {
      if (calm.matches || age > 1) { old.remove(); continue; }
      if (old.matches('.leaving')) continue;
      // Caught halfway, it dims from where it is.
      const { opacity, transform } = getComputedStyle(old);
      Object.assign(old.style, { opacity, transform });
      old.className = 'glow leaving';
      old.addEventListener('animationend', e => { if (e.animationName === 'dim') old.remove(); });
    }
    if (!calm.matches) glow.classList.add('coming');
    room.prepend(glow);
  }

  function change(index, animate = false, control) {
    const next = (index + choices.length) % choices.length;
    const item = choices[next];
    reveal(item);
    keepPreviewInView(control || item, animate);
    if (next === current && animate) return;
    $('.outgoing', picture)?.remove();
    if (next === current) return;

    const [id, name, description] = HOMES.find(([home]) => home === item.dataset.home);
    if ($('img', item).naturalWidth) fadeFrom(screen, screen, picture);
    light(id);
    screen.src = shot(id);
    screen.alt = name + '. ' + description;
    picture.href = item.href;
    picture.setAttribute('aria-label', `View ${name} at full size`);
    choices[current].removeAttribute('aria-current');
    choices[current].tabIndex = -1;
    item.setAttribute('aria-current', 'true');
    item.tabIndex = 0;
    $('strong', station).textContent = name;
    $('span', station).textContent = `Home screen ${next + 1} of ${choices.length}`;
    current = next;
  }

  choices.forEach((item, i) => {
    item.tabIndex = i === current ? 0 : -1;
    item.addEventListener('click', e => {
      if (!localClick(e)) return;
      e.preventDefault();
      change(i, e.detail > 0);
    });
    item.addEventListener('focus', () => reveal(item));
  });
  for (const button of $$('button', tuner)) {
    button.hidden = false;
    const step = button.classList.contains('next') ? 1 : -1;
    button.addEventListener('click', e => change(current + step, e.detail > 0, button));
  }
  root.classList.add('gallery');
  addEventListener('resize', () => reveal(choices[current]));

  // The figures share a grid cell on wide screens.
  function feature(index) {
    const from = $('.showing > img', tour), to = $('img', panels[index]);
    panels.forEach((panel, i) => {
      panel.classList.toggle('showing', i === index);
      if (i === index) links[i].setAttribute('aria-current', 'true');
      else links[i].removeAttribute('aria-current');
    });
    if (from && from !== to && to.complete && to.naturalWidth) fadeFrom(from, to, panels[index]);
  }
  function readHash() {
    const index = links.findIndex(link => link.hash === location.hash);
    if (index >= 0) feature(index);
  }
  // The hidden pictures load shortly before the tour is reached, so none of them pops in.
  new IntersectionObserver((seen, watch) => {
    if (!seen.some(entry => entry.isIntersecting)) return;
    watch.disconnect();
    for (const panel of panels) $('img', panel).loading = 'eager';
  }, { rootMargin: '600px' }).observe(tour);
  feature(0);
  readHash();
  tour.classList.add('touring');
  $('.panels').setAttribute('aria-live', 'polite');
  addEventListener('hashchange', readHash);
  function frameTour(link, smooth) {
    const panel = $('.showing', tour);
    const compare = $('button', panel);
    if (tour.offsetHeight <= innerHeight) {
      tour.scrollIntoView({ block: 'center', behavior: smooth && !calm.matches ? 'smooth' : 'instant' });
    } else if (!fit($('#inside').parentElement, panel, smooth) && !fit(link, panel, smooth)) {
      if (compare && document.activeElement === compare) {
        if (!fit($('img', panel), compare)) fit(compare, compare);
        return;
      }
      if (!fit(link, $('img', panel), smooth)) fit(link, link, smooth);
    }
  }
  links.forEach((link, i) => {
    link.addEventListener('click', e => {
      if (!localClick(e)) return;
      e.preventDefault();
      feature(i);
      history.replaceState(null, '', link.hash);
      // With a remote, a second OK compares the two screens. Pointer users
      // can keep browsing the feature list without a change of focus.
      if (!e.detail) $('button', panels[i])?.focus({ preventScroll: true });
      const rect = panels[i].getBoundingClientRect();
      if (rect.bottom > innerHeight - 12 || rect.top < 12) frameTour(link, e.detail > 0);
    });
  });

  // Compare two actual captures at the same scale. The fallback is a direct
  // link to the second file, so it also works without this script.
  for (const link of $$('figcaption a[data-alt]', tour)) {
    const panel = link.closest('figure');
    const image = $('img', panel);
    const button = document.createElement('button');
    button.type = 'button';
    image.id = panel.id + '-image';
    button.setAttribute('aria-controls', image.id);
    button.textContent = link.textContent;
    const original = { src: image.src, alt: image.alt, label: link.textContent };
    const alternate = { src: link.href, alt: link.dataset.alt, label: link.dataset.return };
    // Fetched right after the first picture, so the swap can fade.
    const ready = new Image();
    image.addEventListener('load', () => { ready.src = alternate.src; }, { once: true });
    button.addEventListener('click', e => {
      const next = image.src === original.src ? alternate : original;
      if (ready.complete && ready.naturalWidth) fadeFrom(image, image, panel);
      image.src = next.src;
      image.alt = next.alt;
      button.textContent = next.label;
      fit(image, button, e.detail > 0);
    });
    link.replaceWith(button);
  }

  // Gamepad focus may follow a pointer click, so :focus-visible alone
  // does not reliably show the current target in every browser.
  let directional = false;
  let focusTop = 0;
  let stripLeft = 0;
  const clear = () => $('.remote-focus')?.classList.remove('remote-focus');
  addEventListener('pointerdown', () => { directional = false; clear(); });
  addEventListener('focusin', e => {
    clear();
    // kit.js focuses before it scrolls. Remember the group's position
    // so instant scrolling can keep it just as steady as smooth scrolling.
    focusTop = scrollY;
    if (strip.contains(e.target)) stripLeft = strip.scrollLeft;
    // Opening a list and returning from it use focus() directly in kit.js.
    if (directional && e.target.matches('a, button')) e.target.classList.add('remote-focus');
  });
  function frameList(list) {
    const trigger = list.previousElementSibling;
    fit(trigger, list);
    if (list.contains(document.activeElement)) {
      document.activeElement.scrollIntoView({ block: 'nearest', behavior: 'instant' });
    }
  }
  addEventListener('click', e => {
    const trigger = e.target.closest('.more[aria-expanded="true"]');
    if (trigger) frameList(trigger.nextElementSibling);
  });
  Page.skip = item => {
    // Enter the row through visible tiles, then allow travel beyond either end.
    if (!strip.contains(item) || strip.contains(document.activeElement)) return false;
    const tile = item.getBoundingClientRect();
    const track = strip.getBoundingClientRect();
    return tile.right <= track.left || tile.left >= track.right;
  };
  Page.went = item => {
    directional = true;
    item.classList.add('remote-focus');
    const list = item.closest('.get')?.querySelector('.list.open');
    if (calm.matches && (list || tuner.contains(item))) {
      scrollTo({ top: focusTop, behavior: 'instant' });
    }
    if (list) return frameList(list);
    if (strip.contains(item)) {
      strip.scrollTo({ left: stripLeft, behavior: 'instant' });
      change(choices.indexOf(item));
    } else if (tuner.contains(item)) keepPreviewInView(item);
    else if (links.includes(item)) frameTour(item, true);
    else if (tour.contains(item)) frameTour($('nav [aria-current]', tour), true);
  };
})();
