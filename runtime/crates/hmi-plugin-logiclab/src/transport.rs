//! The channel to the plugin `LLXPlugin_SwsBridge` inside LLExec: an
//! `AF_UNIX SOCK_SEQPACKET` socket in the abstract namespace. The container of
//! SWS has `Network=host`, so it sees the namespace of the device. The protocol
//! is described at the top of `llexec-plugin/sws_llx.c`.

use std::{fs::File, io, os::fd::FromRawFd, time::Duration};

pub const PROTOCOL: u32 = 1;
const MSG_HELLO: u16 = 1;
const MSG_WELCOME: u16 = 2;
const MSG_GET_SYM: u16 = 3;
const MSG_SYM: u16 = 4;
const MSG_READ: u16 = 5;
const MSG_DATA: u16 = 6;
const MSG_EVENT: u16 = 7;
const MSG_WRITE: u16 = 8;
const MSG_WRITTEN: u16 = 9;
/// The largest message of the plugin.
pub const MAX_MSG: usize = 65536;
/// The most bytes one READ can return (the plugin keeps 32 for the header).
pub const MAX_READ: usize = MAX_MSG - 32;
pub const MAX_RANGES: usize = 1024;

/// What the PLC is doing, as the plugin last heard it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlcState {
    Unknown,
    Running,
    Stopped,
    Stopping,
}

impl PlcState {
    fn from_byte(b: u8) -> PlcState {
        match b {
            1 => PlcState::Running,
            2 => PlcState::Stopped,
            3 => PlcState::Stopping,
            _ => PlcState::Unknown,
        }
    }
}

/// The state that comes with every answer and event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub generation: u32,
    pub plc: PlcState,
}

pub struct Data {
    pub status: Status,
    /// 0 = every range read; otherwise the errno of the range `bad_index`.
    pub error: i32,
    pub bad_index: u32,
    pub bytes: Vec<u8>,
}

pub struct Conn {
    fd: libc::c_int,
    seq: u32,
}

impl Drop for Conn {
    fn drop(&mut self) {
        unsafe { libc::close(self.fd) };
    }
}

fn last_err() -> io::Error {
    io::Error::last_os_error()
}

impl Conn {
    /// Connects to `@<name>`; every receive waits at most `timeout`.
    pub fn connect(name: &str, timeout: Duration) -> io::Result<Conn> {
        let fd =
            unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0) };
        if fd < 0 {
            return Err(last_err());
        }
        let conn = Conn { fd, seq: 0 };
        let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
        addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
        let bytes = name.as_bytes();
        if bytes.len() > addr.sun_path.len() - 2 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "socket name too long",
            ));
        }
        for (i, b) in bytes.iter().enumerate() {
            addr.sun_path[i + 1] = *b as libc::c_char; // sun_path[0] = 0: abstract
        }
        let len = (std::mem::size_of::<libc::sa_family_t>() + 1 + bytes.len()) as libc::socklen_t;
        let tv = libc::timeval {
            tv_sec: timeout.as_secs() as _,
            tv_usec: timeout.subsec_micros() as _,
        };
        unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                &tv as *const _ as *const libc::c_void,
                std::mem::size_of::<libc::timeval>() as libc::socklen_t,
            );
            if libc::connect(fd, &addr as *const _ as *const libc::sockaddr, len) < 0 {
                return Err(last_err());
            }
        }
        Ok(conn)
    }

    fn send(&mut self, ty: u16, body: &[u8]) -> io::Result<u32> {
        self.seq = self.seq.wrapping_add(1);
        let mut m = Vec::with_capacity(8 + body.len());
        m.extend_from_slice(&ty.to_le_bytes());
        m.extend_from_slice(&0u16.to_le_bytes());
        m.extend_from_slice(&self.seq.to_le_bytes());
        m.extend_from_slice(body);
        let r = unsafe {
            libc::send(
                self.fd,
                m.as_ptr() as *const libc::c_void,
                m.len(),
                libc::MSG_NOSIGNAL,
            )
        };
        if r != m.len() as isize {
            return Err(last_err());
        }
        Ok(self.seq)
    }

    /// One message, with the file descriptor it may carry.
    fn recv(&mut self) -> io::Result<(Vec<u8>, Option<File>)> {
        let mut buf = vec![0u8; MAX_MSG];
        let mut iov = libc::iovec {
            iov_base: buf.as_mut_ptr() as *mut libc::c_void,
            iov_len: buf.len(),
        };
        let mut cbuf = [0u8; 64];
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cbuf.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = cbuf.len() as _;
        let n = unsafe { libc::recvmsg(self.fd, &mut msg, libc::MSG_CMSG_CLOEXEC) };
        if n < 0 {
            return Err(last_err());
        }
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the plugin closed the channel",
            ));
        }
        let mut file = None;
        unsafe {
            let mut c = libc::CMSG_FIRSTHDR(&msg);
            while !c.is_null() {
                if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                    let fd = std::ptr::read_unaligned(libc::CMSG_DATA(c) as *const libc::c_int);
                    file = Some(File::from_raw_fd(fd));
                }
                c = libc::CMSG_NXTHDR(&msg, c);
            }
        }
        buf.truncate(n as usize);
        if buf.len() < 8 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "short message"));
        }
        Ok((buf, file))
    }

    /// Waits for the answer to `seq` of type `ty`; the events on the way go to
    /// `on_event`.
    fn answer(
        &mut self,
        ty: u16,
        seq: u32,
        on_event: &mut dyn FnMut(Status, u32),
    ) -> io::Result<(Vec<u8>, Option<File>)> {
        loop {
            let (m, f) = self.recv()?;
            let t = u16::from_le_bytes([m[0], m[1]]);
            let s = u32::from_le_bytes([m[4], m[5], m[6], m[7]]);
            if t == MSG_EVENT && m.len() >= 20 {
                on_event(
                    status_at(&m, 8),
                    u32::from_le_bytes([m[16], m[17], m[18], m[19]]),
                );
                continue;
            }
            if t == ty && s == seq {
                return Ok((m, f));
            }
        }
    }

    pub fn hello(&mut self, on_event: &mut dyn FnMut(Status, u32)) -> io::Result<(u32, Status)> {
        let seq = self.send(MSG_HELLO, &PROTOCOL.to_le_bytes())?;
        let (m, _) = self.answer(MSG_WELCOME, seq, on_event)?;
        if m.len() < 24 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "short WELCOME"));
        }
        let proto = u32::from_le_bytes([m[8], m[9], m[10], m[11]]);
        Ok((proto, status_at(&m, 12)))
    }

    /// The symbol table: the plugin passes the open file, so the path inside
    /// the container does not matter.
    pub fn symbols(&mut self, on_event: &mut dyn FnMut(Status, u32)) -> io::Result<String> {
        let seq = self.send(MSG_GET_SYM, &[])?;
        let (m, f) = self.answer(MSG_SYM, seq, on_event)?;
        let err = i32::from_le_bytes([m[8], m[9], m[10], m[11]]);
        if err != 0 {
            return Err(io::Error::from_raw_os_error(err));
        }
        let mut f =
            f.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "SYM without a file"))?;
        let mut s = String::new();
        io::Read::read_to_string(&mut f, &mut s)?;
        Ok(s)
    }

    /// Reads the ranges `(address, length)` in one message.
    pub fn read(
        &mut self,
        ranges: &[(u64, u32)],
        on_event: &mut dyn FnMut(Status, u32),
    ) -> io::Result<Data> {
        let mut body = Vec::with_capacity(4 + ranges.len() * 12);
        body.extend_from_slice(&(ranges.len() as u32).to_le_bytes());
        for (a, l) in ranges {
            body.extend_from_slice(&a.to_le_bytes());
            body.extend_from_slice(&l.to_le_bytes());
        }
        let seq = self.send(MSG_READ, &body)?;
        let (m, _) = self.answer(MSG_DATA, seq, on_event)?;
        if m.len() < 24 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "short DATA"));
        }
        Ok(Data {
            error: i32::from_le_bytes([m[8], m[9], m[10], m[11]]),
            status: status_at(&m, 12),
            bad_index: u32::from_le_bytes([m[20], m[21], m[22], m[23]]),
            bytes: m[24..].to_vec(),
        })
    }

    /// Writes the ranges `(address, bytes)` in one message, with the
    /// generation the addresses come from (phase 2). `Ok(0)` = written;
    /// otherwise the errno of the plugin (EPERM writes off, ESTALE other
    /// generation or PLC not running, EACCES outside DATA and RETAIN) and the
    /// index of the range.
    pub fn write(
        &mut self,
        generation: u32,
        ranges: &[(u64, Vec<u8>)],
        on_event: &mut dyn FnMut(Status, u32),
    ) -> io::Result<(i32, u32, Status)> {
        let mut body = Vec::with_capacity(8 + ranges.iter().map(|r| 12 + r.1.len()).sum::<usize>());
        body.extend_from_slice(&generation.to_le_bytes());
        body.extend_from_slice(&(ranges.len() as u32).to_le_bytes());
        for (a, b) in ranges {
            body.extend_from_slice(&a.to_le_bytes());
            body.extend_from_slice(&(b.len() as u32).to_le_bytes());
            body.extend_from_slice(b);
        }
        if body.len() + 8 > MAX_MSG {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "write too large",
            ));
        }
        let seq = self.send(MSG_WRITE, &body)?;
        let (m, _) = self.answer(MSG_WRITTEN, seq, on_event)?;
        if m.len() < 24 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "short WRITTEN"));
        }
        Ok((
            i32::from_le_bytes([m[8], m[9], m[10], m[11]]),
            u32::from_le_bytes([m[20], m[21], m[22], m[23]]),
            status_at(&m, 12),
        ))
    }

    /// Takes the events that arrived while nobody asked anything.
    pub fn drain_events(&mut self, on_event: &mut dyn FnMut(Status, u32)) -> io::Result<()> {
        loop {
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut pfd, 1, 0) } <= 0 {
                return Ok(());
            }
            let (m, _) = self.recv()?;
            if u16::from_le_bytes([m[0], m[1]]) == MSG_EVENT && m.len() >= 20 {
                on_event(
                    status_at(&m, 8),
                    u32::from_le_bytes([m[16], m[17], m[18], m[19]]),
                );
            }
        }
    }
}

fn status_at(m: &[u8], o: usize) -> Status {
    Status {
        generation: u32::from_le_bytes([m[o], m[o + 1], m[o + 2], m[o + 3]]),
        plc: PlcState::from_byte(m[o + 4]),
    }
}
