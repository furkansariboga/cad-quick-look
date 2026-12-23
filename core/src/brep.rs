//! STEP, IGES and BREP. Open CASCADE reads them in a process of its own, the
//! `cad-reader` in `../reader`, because damaged files can make it hang or crash.
//!
//! The answer is a `u32`, 0 for success. After any other number comes a message.
//! After 0: the counts of vertices, indices, groups and edges as `u64`, the
//! origin as three `f64`, and then positions, normals, indices, groups and edges.

use crate::ffi;
use crate::model::{Color, Error, Group, LoadOptions, Model, Result};
use std::io::{BufReader, PipeReader, PipeWriter, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub enum Format {
    Step,
    Iges,
    Brep,
}

const DAMAGED: &str = "The geometry in this file is damaged.";

/// Generous for large files on slow computers, but not endless.
fn time_limit(size: usize) -> Duration {
    Duration::from_secs((30 + size as u64 / 250_000).min(600))
}

/// Something that ends the reader when it is dropped.
enum Reader {
    Process(Child),
    Service(#[allow(dead_code)] ffi::RunningReader),
}
impl Drop for Reader {
    fn drop(&mut self) {
        if let Reader::Process(child) = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn start(format: Format, max_triangles: usize, input: PipeReader, output: PipeWriter) -> Result<Reader> {
    let format = match format {
        Format::Step => c"step",
        Format::Iges => c"iges",
        Format::Brep => c"brep",
    };
    const MISSING: &str = "The reader for this format can't be started.";
    if ffi::has_reader_service() {
        let running = ffi::start_reader(format, max_triangles, &input, &output).ok_or(MISSING)?;
        return Ok(Reader::Service(running));
    }
    let program = std::env::current_exe().map_err(|_| MISSING)?.with_file_name("cad-reader");
    let child = Command::new(program)
        .arg(format.to_string_lossy().as_ref())
        .arg(max_triangles.to_string())
        .env_clear()
        .stdin(input)
        .stdout(output)
        .stderr(Stdio::null())
        .spawn();
    Ok(Reader::Process(child.map_err(|_| MISSING)?))
}

pub fn load(data: &[u8], format: Format, options: &LoadOptions) -> Result<Model> {
    options.check()?;
    let no_pipe = |_| Error::from("The system has no resources left to read this file.");
    let (input, mut to_reader) = std::io::pipe().map_err(no_pipe)?;
    let (from_reader, output) = std::io::pipe().map_err(no_pipe)?;
    ffi::ignore_closed_pipe(&to_reader);
    let reader = start(format, options.max_triangles, input, output)?;
    let begin = Instant::now();
    let limit = ffi::reader_time_limit().unwrap_or(time_limit(data.len()));
    thread::scope(|scope| {
        scope.spawn(move || {
            // The reader may stop early. Then its answer says why.
            let _ = to_reader.write_all(data);
        });
        let (sender, receiver) = channel();
        scope.spawn(move || {
            let _ = sender.send(receive(BufReader::with_capacity(1 << 18, from_reader)));
        });
        let result = loop {
            match receiver.recv_timeout(Duration::from_millis(20)) {
                Ok(result) => break result,
                Err(RecvTimeoutError::Disconnected) => break Err(DAMAGED.into()),
                Err(RecvTimeoutError::Timeout) => {
                    if let Err(e) = options.check() {
                        break Err(e);
                    }
                    if begin.elapsed() > limit {
                        break Err("This file takes too long to read. It may be damaged.".into());
                    }
                }
            }
        };
        // Also ends the threads, because it closes the other end of the pipes.
        drop(reader);
        result
    })
}

fn values<const N: usize, T>(input: &mut impl Read, count: u64, convert: impl Fn([u8; N]) -> T) -> std::io::Result<Vec<T>> {
    // The count may be wrong, so don't trust it with much memory.
    let mut result = Vec::with_capacity(count.min(1 << 20) as usize);
    let mut bytes = [0; N];
    for _ in 0..count {
        input.read_exact(&mut bytes)?;
        result.push(convert(bytes));
    }
    Ok(result)
}
fn part<const N: usize>(bytes: &[u8], index: usize) -> [u8; N] {
    std::array::from_fn(|i| bytes[index * N + i])
}
fn point(b: [u8; 12]) -> [f32; 3] {
    [0, 1, 2].map(|k| f32::from_le_bytes(part(&b, k)))
}

/// Doesn't trust the reader either: a malicious file may have taken it over.
fn receive(mut input: impl Read) -> Result<Model> {
    let mut read = || -> std::io::Result<Result<(Model, [f64; 3])>> {
        if values(&mut input, 1, u32::from_le_bytes)? != [0] {
            let mut message = Vec::new();
            input.by_ref().take(500).read_to_end(&mut message)?;
            return Ok(Err(Error::Message(String::from_utf8_lossy(&message).into_owned().into())));
        }
        let counts = values(&mut input, 4, u64::from_le_bytes)?;
        let origin = values(&mut input, 3, f64::from_le_bytes)?;
        let model = Model {
            positions: values(&mut input, counts[0], point)?,
            normals: values(&mut input, counts[0], point)?,
            indices: values(&mut input, counts[1], u32::from_le_bytes)?,
            groups: values(&mut input, counts[2], |b: [u8; 16]| Group {
                color: (b[8] != 0).then(|| Color::new(b[12], b[13], b[14], b[15])),
                first_index: u32::from_le_bytes(part(&b, 0)),
                index_count: u32::from_le_bytes(part(&b, 1)),
            })?,
            edges: values(&mut input, counts[3], |b: [u8; 24]| [point(part(&b, 0)), point(part(&b, 1))])?,
            unit: "mm",
            ..Model::default()
        };
        Ok(Ok((model, [origin[0], origin[1], origin[2]])))
    };
    let (mut model, origin) = read().map_err(|_| Error::from(DAMAGED))??;
    let fits = |g: &Group| u64::from(g.first_index) + u64::from(g.index_count) <= model.indices.len() as u64;
    let sound = model.indices.iter().all(|&i| (i as usize) < model.positions.len())
        && model.indices.len() % 3 == 0
        && model.groups.iter().all(fits)
        && model.positions.iter().chain(&model.normals).chain(model.edges.iter().flatten()).flatten().all(|c| c.is_finite())
        && origin.iter().all(|c| c.is_finite());
    if !sound || (model.indices.is_empty() && model.edges.is_empty()) {
        return Err(DAMAGED.into());
    }
    model.recenter(origin);
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(index: u32, x: f32) -> Vec<u8> {
        let mut a = 0u32.to_le_bytes().to_vec();
        [3u64, 3, 1, 0].iter().for_each(|c| a.extend(c.to_le_bytes()));
        [5f64, 0.0, 0.0].iter().for_each(|c| a.extend(c.to_le_bytes()));
        for c in [0.0, 0.0, 0.0, x, 0.0, 0.0, 0.0, 1.0, 0.0f32].iter().chain([[0.0, 0.0, 1.0]; 3].iter().flatten()) {
            a.extend(c.to_le_bytes());
        }
        [0, 1, index, 0, 3, 1].iter().for_each(|c: &u32| a.extend(c.to_le_bytes()));
        a.extend([1, 2, 3, 4]);
        a
    }

    #[test]
    fn answers_of_the_reader() {
        let good = answer(2, 2.0);
        let m = receive(&good[..]).unwrap();
        assert_eq!((m.size, m.center), ([2.0, 1.0, 0.0], [6.0, 0.5, 0.0]));
        assert_eq!(m.groups[0].color, Some(Color::new(1, 2, 3, 4)));
        for n in 0..good.len() {
            assert!(receive(&good[..n]).is_err());
        }
        assert!(receive(&answer(3, 2.0)[..]).is_err());
        assert!(receive(&answer(2, f32::NAN)[..]).is_err());
        assert_eq!(receive(&b"\x01\0\0\0Too bad."[..]).unwrap_err().to_string(), "Too bad.");
    }
}
