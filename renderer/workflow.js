// One editing workspace. Existing controls retain their editor/session handlers.
(() => {
  const el = id => document.getElementById(id);
  const make = (tag, cls, text) => {
    const node = document.createElement(tag); node.className = cls;
    if (text) node.textContent = text;
    return node;
  };
  document.body.classList.add('editor-workspace');
  const layout = document.querySelector('.layout');
  const stage = document.querySelector('.stage');
  const segments = document.querySelector('.segments');
  const [detectCard, restoreCard, exportCard] = document.querySelectorAll('.panel-scroll > .card');
  const toolbar = make('nav', 'editor-toolbar'); toolbar.setAttribute('aria-label', 'Editor tools');
  layout.before(toolbar);
  toolbar.append(el('openBtn'));
  el('openBtn').classList.remove('btn-primary');
  let activeDialog = null, returnFocus = null;
  function closeDialog() {
    if (!activeDialog) return;
    activeDialog.classList.add('hidden'); activeDialog = null;
    returnFocus?.focus();
  }
  function toolDialog(title, card, primary = false) {
    const button = make('button', 'btn' + (primary ? ' btn-primary' : ''), title);
    toolbar.append(button);
    const modal = make('div', 'help-modal hidden editor-dialog');
    modal.setAttribute('role', 'dialog'); modal.setAttribute('aria-modal', 'true');
    modal.setAttribute('aria-label', title);
    const box = make('div', 'help-card');
    const header = make('div', 'help-head');
    const close = make('button', 'btn', 'Back to editor');
    header.append(make('h2', 'help-title', title), close);
    const body = make('div', 'help-body');
    // Attach before moving controls: editor lookups must continue to resolve.
    document.body.append(modal); modal.append(box); box.append(header, body); body.append(card);
    button.onclick = () => {
      closeDialog(); returnFocus = button; activeDialog = modal;
      modal.classList.remove('hidden'); close.focus();
    };
    close.onclick = closeDialog;
    modal.addEventListener('click', event => { if (event.target === modal) closeDialog(); });
    modal.addEventListener('keydown', event => {
      if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); closeDialog(); }
      if (event.key !== 'Tab') return;
      const items = [...modal.querySelectorAll('button, input, select, summary, [tabindex="0"]')].filter(n => !n.disabled && n.getClientRects().length);
      const first = items[0], last = items[items.length - 1];
      if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
      else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
    });
    return button;
  }
  const findButton = toolDialog('Find commercials', detectCard);
  toolbar.append(el('undoBtn'), el('redoBtn'));
  const spacer = make('span', 'toolbar-spacer'); toolbar.append(spacer);
  const rack = document.querySelector('.panel-scroll');
  rack.append(restoreCard);
  const liveSwitch = make('label', 'switch native-live-switch');
  const live = make('input', ''); live.type = 'checkbox'; live.id = 'nativeLiveEffects';
  liveSwitch.append(live, document.createTextNode('Live picture preview'));
  restoreCard.querySelector('.card-title').after(liveSwitch);
  live.addEventListener('change', () => applyLiveColor());
  // Group by how the user can judge an adjustment, not by filter order.
  const enhance = el('enhancePreset').closest('.field');
  const colorSwitch = el('colorEnabled').closest('.switch');
  const colorControls = el('colorControls');
  const drift = el('audioDrift').closest('.field');
  const repair = el('repairTears').closest('.switch');
  const repairHelp = repair.nextElementSibling;
  const normalize = el('normalizeAudio').closest('.switch');
  const normalizeHelp = normalize.nextElementSibling;
  const sampleButton = el('previewSampleBtn');
  const sampleHelp = sampleButton.nextElementSibling;
  restoreCard.querySelectorAll(':scope > .sub-label').forEach(node => node.remove());
  const liveGroup = make('section', 'enhancement-group');
  const sampleGroup = make('section', 'enhancement-group sample-only-group');
  const sampleAction = make('div', 'sample-action');
  restoreCard.append(liveGroup, sampleGroup, sampleAction);
  liveGroup.append(make('h3', '', 'Live preview'), liveSwitch);
  const liveHelp = make('p', 'enhancement-help');
  liveGroup.append(liveHelp, enhance, colorSwitch, colorControls, el('liveNote'), drift);
  const audioHelp = make('p', 'enhancement-help'); liveGroup.append(audioHelp);
  sampleGroup.append(make('h3', '', 'Rendered sample only'),
    make('p', 'enhancement-help', 'These changes apply on export. Render a sample to see or hear them.'),
    repair, repairHelp, el('tearNotice'), normalize, normalizeHelp);
  sampleButton.textContent = 'Render 6-second sample';
  sampleHelp.textContent = 'From the playhead, with all enabled picture and sound settings applied — including the live adjustments above.';
  sampleHelp.classList.add('enhancement-help');
  sampleAction.append(sampleButton, sampleHelp);
  restoreCard.querySelector('.card-title').textContent = 'Picture & sound';
  const restoreButton = make('button', 'btn', 'Picture & sound');
  toolbar.append(restoreButton);
  restoreButton.onclick = () => { rack.scrollTop = 0; el('repairTears').focus(); };
  const exportButton = toolDialog('Export video…', exportCard, true);
  el('detectBtn').textContent = 'Find commercials';
  el('exportTarget').options[0].textContent = 'Keep commercials';
  el('exportTarget').options[1].textContent = 'Keep the show';
  [el('detectBtn'), el('exportBtn'), el('previewSampleBtn')].forEach(button => button.addEventListener('click', closeDialog));
  // Basic presets stay visible; detailed detector tuning is one disclosure.
  const advanced = make('details', 'editor-details'); advanced.append(make('summary', '', 'Adjust detection settings'));
  detectCard.append(advanced);
  [...detectCard.querySelectorAll(':scope > .field')].slice(1).forEach(field => advanced.append(field));
  advanced.append(detectCard.querySelector('.sample-box'), detectCard.querySelector('.tips'));
  document.querySelector('.panel').classList.remove('hidden');
  document.querySelector('.topbar .mini-switch').classList.add('hidden');
  el('saveEditsBtn').classList.add('quiet-save');
  const cuts = make('div', 'cutting-toolbar'); cuts.setAttribute('aria-label', 'Cutting controls');
  stage.append(cuts);
  cuts.append(el('inBtn'), el('outBtn'), el('splitBtn'));
  el('inBtn').textContent = 'Set start'; el('outBtn').textContent = 'Set end';
  const keep = make('button', 'btn btn-small', 'Mark commercial'); cuts.append(keep);
  keep.onclick = () => { if (state.selected != null) toggleSegment(state.selected); };
  cuts.append(el('mergePrevBtn'), el('mergeNextBtn'));
  stage.append(cuts, el('kbdHint'));
  const bulk = make('details', 'editor-details bulk-tools');
  bulk.append(make('summary', '', 'Bulk actions'), el('keepAllBtn'), el('invertBtn'));
  segments.append(bulk);
  document.querySelector('.seg-actions').remove();
  const heading = document.querySelector('.segments-head');
  heading.prepend(make('h2', '', 'Tape sections'));
  const filter = make('label', 'clip-filter');
  const all = make('input', ''); all.type = 'checkbox'; all.checked = true;
  filter.append(all, document.createTextNode('Show program clips')); heading.append(filter);
  const totals = make('div', 'cut-totals'); totals.setAttribute('role', 'status');
  const selected = make('div', 'selected-cut');
  selected.append(make('span', 'selected-caption', 'Selected clip'));
  const range = make('strong', ''); selected.append(range);
  const reviewBar = make('div', 'section-review-bar');
  heading.after(reviewBar);
  reviewBar.append(selected, el('reviewDeck'));
  heading.append(totals);
  const next = make('button', 'btn btn-small', 'Next to review'); heading.append(next, bulk);
  next.onclick = () => nextProposedBreak();
  const playbackRow = el('playbackStatus').parentElement;
  playbackRow.classList.add('playback-recovery');
  function recovery() { playbackRow.classList.toggle('hidden', !el('playbackStatus').textContent); }
  new MutationObserver(recovery).observe(el('playbackStatus'), { childList: true, subtree: true }); recovery();
  function sync() {
    const loaded = !!state.filePath;
    liveSwitch.classList.toggle('hidden', !getPlayer().native);
    liveHelp.textContent = getPlayer().native
      ? 'Turn on live picture preview to adjust color, RGB balance, denoise and sharpening while watching. Turn it off to compare the original picture.'
      : 'Color previews automatically. Denoise and sharpening are approximations in the built-in player; render a sample to check them.';
    audioHelp.textContent = getPlayer().native
      ? 'Audio timing previews immediately, independently of the picture switch.'
      : 'Delaying audio previews live. Moving audio earlier needs a rendered sample.';
    findButton.disabled = restoreButton.disabled = exportButton.disabled = !loaded;
    const kept = state.segments.filter(s => s.keep);
    const pending = kept.filter(s => s.reviewStatus === 'proposed').length;
    const duration = kept.reduce((sum, s) => sum + s.duration, 0);
    totals.textContent = `${kept.length} commercial breaks · ${fmtDur(duration)} total · ${pending} to review`;
    next.disabled = !pending;
    const seg = state.segments.find(s => s.id === state.selected);
    keep.disabled = !seg;
    keep.textContent = seg?.keep ? 'Mark as program' : 'Mark commercial';
    range.textContent = seg ? `${fmtTime(seg.start)} – ${fmtTime(seg.end)} (${fmtDur(seg.duration)})` : 'Select a clip on the timeline';
    for (const row of el('segmentList').querySelectorAll('.seg-row')) {
      const clip = state.segments.find(s => String(s.id) === row.dataset.segId);
      row.classList.toggle('hidden', !all.checked && !clip?.keep);
    }
    empty.classList.toggle('hidden', kept.length > 0 || all.checked);
    empty.textContent = loaded ? 'Find commercials, or select a timeline clip and mark it as a commercial.' : 'Open a tape to begin.';
  }
  const empty = make('div', 'empty-note'); el('segmentList').after(empty);
  all.addEventListener('change', sync);
  const observer = new MutationObserver(sync);
  observer.observe(el('segCount'), { childList: true });
  observer.observe(el('reviewState'), { childList: true });
  observer.observe(el('reviewDeck'), { attributes: true, attributeFilter: ['class'] });
  observer.observe(el('fileLabel'), { childList: true });
  sync();
})();





