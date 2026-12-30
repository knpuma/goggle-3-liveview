from pathlib import Path
for prefix in ['reference/Studio/src','previous/Studio/src','Studio/src']:
    src=Path(prefix)
    ui=src/'ui.rs'
    ui.write_text(ui.read_text().replace('fn preview(', 'pub(crate) fn preview(', 1))
    b=src/'benchmark.rs'
    b.write_text(b.read_text().replace('count > TARGET', 'count > 900',1))
    h=src/'health.rs'
    assert 'static HELPERS:' in h.read_text()
    with h.open('a') as f:
        f.write('\n#[cfg(test)] pub(crate) fn benchmark_children() -> usize { HELPERS.lock().unwrap().len() }\n')
    e=src/'engine.rs'
    s=e.read_text()
    s=s.replace('"-re", "-readrate_initial_burst", "0.001", "-r", "30"', '"-r", "30"')
    # Drive the compressed fixture in actual frame packets at 30Hz. Pacing
    # before the tap prevents decoder probing from preloading future video.
    off=s.index('std::io::copy(&mut std::fs::File::open(path)')
    end=s.index('if let Some(source) = &link.direct',off)
    s=s[:off]+r"""
                let data=std::fs::read(path).map_err(err)?;
                let sizes=std::fs::read_to_string(PathBuf::from(path).with_extension("sizes")).map_err(err)?;
                let start=*compressed_check::BEGIN.get().unwrap();
                for lap in 0..2 {
                    let mut pos=0;
                    for (i,line) in sizes.lines().enumerate(){
                        let n=line.parse::<usize>().unwrap();
                        let t=start+Duration::from_secs_f64((lap*150+i) as f64/30.);
                        thread::sleep(t.saturating_duration_since(Instant::now()));
                        link.write_all(&data[pos..pos+n]).map_err(err)?;
                        pos+=n;
                    }
                    assert_eq!(pos,data.len());
                }
                """+s[end:]
    body=Path('fixtures/pipe.rs').read_text()
    if prefix.startswith('reference'):
        body=body.replace('let epoch=Instant::now();','').replace('record_at(', 'record(').replace(',epoch)',')')
        a=body.rindex('                if secs==6')
        body=body[:a]+body[body.index('            }\n            for (i,f)',a):]
    e.write_text(s+'\n'+body)
