#[cfg(test)]
mod compressed_check {
    use super::*;
    pub(super) static BEGIN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    #[test]
    #[ignore]
    fn four_inputs() {
        let run=std::env::var("TEST_MODE").unwrap();
        let preload=run=="P";
        let dir=std::env::var("FPV_FIXTURES").unwrap();
        let tag=env!("CARGO_PKG_VERSION");
        println!("PIPE_BUILD {run} {tag} {}", std::env::consts::ARCH);
        let mut p=Profile::default();
        if run=="A" {p.direct=true;}
        assert!(p.direct && !p.hevc);
        let feeds: Vec<_>=(0..4).map(|_|Arc::new(Feed::default())).collect();
        let mut jobs=Vec::new();
        let mut writers=Vec::new();
        let mut staging=[None,None,None,None];
        let mut last=[0;4];
        let mut shown=[0;4];
        let mut mon=crate::health::Monitor::default();
        let begin=Instant::now()+Duration::from_millis(450);
        BEGIN.set(begin).unwrap();
        let rec=if preload {begin+Duration::from_millis(3400)}else{Instant::now()};
        for (i,f) in feeds.iter().enumerate(){
            jobs.push(connect(format!("demo:{dir}/channel-{}.h264",i+1),f.clone(),p));
        }
        let mut window=0;
        while !jobs.iter().all(Work::finished){
            assert!(begin.elapsed()<Duration::from_secs(60));
            if writers.is_empty() && Instant::now()>=rec {
                let epoch=Instant::now();
                println!("ARM {run} at {} ms", begin.elapsed().as_millis());
                writers.push(record_at(feeds.clone(),p,"Mosaic".into(),Default::default(),epoch));
                for (i,f) in feeds.iter().enumerate(){
                    writers.push(record_at(vec![f.clone()],p,format!("Pilot-{i}"),Default::default(),epoch));
                }
            }
            mon.poll(true);
            let secs=begin.elapsed().as_secs();
            if secs>window{
                window=secs;
                if (2..=8).contains(&window) {
                    if let (Some(cpu),Some(rss))=(mon.reading.cpu,mon.reading.ram){
                        println!("PIPE_SAMPLE {run} {window} {cpu} {rss}");
                    }
                }
                if secs==6 {
                    println!("PIPE_HELPERS {run} {}",crate::health::benchmark_children());
                }
                if secs==6 {
                    for f in &feeds {
                        let method=f.record_method().unwrap();
                        println!("METHOD {run} {method} {:?} {:?}", f.source_fps(), f.bitrate());
                        assert_eq!(method,"copy");
                    }
                }
            }
            for (i,f) in feeds.iter().enumerate(){
                if let Some((frame,_))=f.preview(false) {
                    if frame.number!=last[i]{
                        shown[i]+=1;
                        last[i]=frame.number;
                        std::hint::black_box(crate::ui::preview(&mut staging[i],&frame.pixels,[960,540],2));
                    }
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
        for j in jobs {j.join().unwrap();}
        for j in &writers {j.stop();}
        for j in writers {j.join().unwrap();}
        let mut paths=std::fs::read_dir(std::env::var("FPV_TEST_DIR").unwrap()).unwrap().map(|p|p.unwrap().path()).filter(|p|p.extension().and_then(|s|s.to_str())==Some("mp4")).collect::<Vec<_>>();
        paths.sort();
        assert_eq!(paths.len(),5);
        let counts=paths.iter().map(|p|crate::benchmark::samples(p).unwrap()).collect::<Vec<_>>();
        let received=feeds.iter().map(|f|f.count.load(Relaxed)).collect::<Vec<_>>();
        println!("PIPE_RESULT {run} {:?} {:?} {:?} {} {}",received,shown,counts,begin.elapsed().as_secs_f64(),crate::media::encoder_status());
        assert_eq!(received,[300;4]);
        if p.direct && !preload { assert_eq!(counts[1..],[300;4]); }
        // The next keyframe after 3.4s is at 4s: without preroll only 180 pictures remain.
        if preload { assert!(counts[1..].iter().all(|&n|n>180)); }
    }
}
