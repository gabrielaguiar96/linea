//! Spike: `opus_probe <model dir> <lyrics file> <threads> <batch>`: how long a Marian model takes, and what it says.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let lines: Vec<String> = std::fs::read_to_string(&args[1]).unwrap().lines().map(String::from).collect();
    let (threads, batch) = (args[2].parse().unwrap(), args[3].parse().unwrap());
    for beam in [1, 2, 4] {
        for chunk in lines.chunks(batch) {
            let (load, ms, out) = linea_translate::opus(args[0].as_ref(), ">>pob<<", chunk, threads, beam).unwrap();
            println!("beam {beam}: load {load} ms, {} lines in {ms} ms", chunk.len());
            chunk.iter().zip(out).for_each(|(from, to)| println!("  {from} => {to}"));
        }
    }
}
