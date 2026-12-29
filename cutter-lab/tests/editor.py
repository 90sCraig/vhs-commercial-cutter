"""Run after cargo build. Real Rust state/save/draft routes and headless Chromium."""
from pathlib import Path
import hashlib
import json
import os
import subprocess
import tempfile

from playwright.sync_api import sync_playwright

LAB = Path(__file__).resolve().parents[1]
BIN = LAB / 'target' / 'debug' / ('cutter-lab.exe' if os.name == 'nt' else 'cutter-lab')
INIT = """() => {
  const picture = time => ({current:{score:1, signals:[]}, candidate:{time, score:2, signals:[]}});
  const rows = [
    {start:0,end:6,keep:false,reason:'lead_in_review',alternative:6},
    {start:6,end:12,keep:true,reason:'auto_spot_review',earlier:3,alternative:12,pictureIn:picture(4)},
    {start:12,end:18,keep:true,reason:'commercial_spot_cadence',tailEnd:20,pictureOut:picture(21)},
    {start:18,end:24,keep:false,reason:'program'}];
  through=duration; captureDetector({progress:1, segments:rows}); loadList(rows,false);
  window.finalRows=rows.map((s,i)=>i===0?{...s,keep:true,reason:'visual_recovery'}:i===1?{...s,reason:'program',keep:false}:s);
  window.finish=()=>advance({progress:1,segments:finalRows});
}"""
CASES = {
    'earlier': "$('earlykeep').click()",
    'tail': "$('tailkeep').click()",
    'picture in': "$('signalRows').querySelectorAll('button')[1].click()",
    'picture out': "$('signalRows').querySelectorAll('button')[3].click()",
    'trim': "$('alttrim').click()",
    'drop': "$('autodrop').click()",
    'toggle': 'toggleInclude(0)',
    'accept': "mark('confirmed')",
    'teach': "mark('teach')",
    'break': 'reviewBreak(true)',
    'split': 'head=9;split()',
    'merge': 'merge()',
    'nudge': "await nudge(1,'break')",
    'row nudge': "await nudge(-1,'row')",
    'match': "matches=[{start:2,end:5,keep:true}];$('hits').replaceChildren(new Option('Match','0'));$('apply').onclick()",
    'undo': 'toggleInclude(0);merge();undoEdit()',
}


def check(page, url):
    page.on('dialog', lambda dialog: dialog.accept())
    page.goto(url)
    page.wait_for_function("loaded && $('scan').textContent==='Scan complete'", timeout=15000)
    errors = []
    for end in (18, 24):
        page.evaluate(INIT)
        ok = page.evaluate("""end=>{
          through=end;loadList(segments.filter(s=>s.end<=end),false);finish();
          return payload()===JSON.stringify(normalize(finalRows,duration))&&!dirty();
        }""", end)
        if not ok:
            errors.append(f'stale provisional rows at {end}')
    page.evaluate(INIT)
    if 'lead-in · excluded' not in page.locator('tbody').first.text_content():
        errors.append('incorrect excluded label')
    assert page.evaluate("""()=>{
      through=18; loadList(segments.slice(0,3),false);toggleInclude(0);selected=1;mark('teach');finish();
      if(!segments[0].confirmed||!segments[1].teach||undo.length!==2)return false;
      undoEdit();return segments[0].keep&&!segments[1].teach&&segments.at(-1).end===duration;
    }""")
    page.evaluate(INIT)
    assert page.evaluate("""()=>{
      reviewBreak(false);finish();undoEdit();
      return !dirty()&&segments[0].keep&&!segments[1].keep&&!skipped.size;
    }""")
    for name, operation in CASES.items():
        page.evaluate(INIT)
        page.evaluate('async()=>{'+operation+'}')
        assert page.evaluate('dirty()'), name
        if name == 'toggle':
            assert 'lead-in · kept' in page.locator('tbody').first.text_content()
        page.wait_for_function('async()=> (await stateRequest()).draft?.seq===draftSeq', timeout=15000)
        expected = page.evaluate('normalize(segments,duration)')
        # Open a second page to recover the actual draft before saving.
        recovered = page.context.new_page()
        recovered.on('dialog', lambda dialog: dialog.accept())
        recovered.goto(url)
        recovered.wait_for_function('loaded && dirty()', timeout=15000)
        assert recovered.evaluate('segments') == expected, name
        recovered.close()
        page.evaluate("post('save')")
        msg = page.locator('#message').text_content()
        if page.evaluate('dirty()') or 'failed' in msg.lower():
            errors.append(f'{name}: {msg}')
        page.evaluate('reopen()')
        assert page.evaluate('normalize(segments,duration)') == expected, (name,msg)
        print(name, msg)
    assert not errors, errors
    # A real change to a persisted decision must still fail verification.
    assert page.evaluate("cutList(segments)!==cutList(segments.map(r=>({...r,keep:!r.keep})))")
    page.evaluate("""()=>{
      const cuts=Array.from({length:24},(_,i)=>({start:i,end:i+1,keep:i%2===0,
        confirmed:true,reason:'manual'}));
      commit(cuts,0,'Alternating seconds');
    }""")
    page.evaluate("post('save')")
    assert not page.evaluate('dirty()')
    page.evaluate("post('export')")
    assert page.locator('#message').get_attribute('data-kind') == 'ok', page.locator('#message').text_content()


def verify_export(tmp):
    output, = Path(tmp).rglob('export-*.mp4')
    streams = json.loads(subprocess.check_output([
        'ffprobe','-v','error','-count_frames','-show_streams','-of','json',output
    ]))['streams']
    video, = [s for s in streams if s['codec_type']=='video']
    audio, = [s for s in streams if s['codec_type']=='audio']
    assert int(video['nb_read_frames']) == 300, video['nb_read_frames']
    assert abs(float(video['duration'])-12) <= 1/25
    assert abs(float(audio['duration'])-float(video['duration'])) <= 1/25
    print('12 cuts:', video['nb_read_frames'], 'frames; video/audio seconds:',video['duration'],audio['duration'])


def main():
    with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
        video = Path(tmp) / 'sample.mp4'
        subprocess.run(['ffmpeg','-loglevel','error','-f','lavfi','-i',
                        'testsrc2=size=320x180:rate=25','-f','lavfi','-i',
                        'aevalsrc=0.45*sin(2*PI*(170+100*t)*t)*(0.55+0.45*sin(7*t)):s=44100','-t','24','-c:v','libx264','-preset','ultrafast',
                        '-c:a','aac',str(video)],check=True)
        digest = hashlib.sha256(video.read_bytes()).digest()
        browser = pw.chromium.launch(executable_path=os.getenv('CHROMIUM'))
        server = subprocess.Popen([BIN,video,'--no-open'],cwd=tmp,stdout=subprocess.PIPE,text=True)
        try:
            check(browser.new_context().new_page(), next(line.strip() for line in server.stdout if line.startswith('http://')))
            verify_export(tmp)
            assert hashlib.sha256(video.read_bytes()).digest() == digest
        finally:
            server.terminate()
            server.wait(timeout=10)
            browser.close()


if __name__ == '__main__':
    main()
