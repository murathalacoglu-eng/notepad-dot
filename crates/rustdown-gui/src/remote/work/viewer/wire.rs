//! vnc-rs 0.6.1 accepts regular codecs but not Tight's two level hints.
//! Extend only its exact initial `SetEncodings` packet. No other message is parsed.
use super::super::vnc_options::{Cursor, Encoding, Options};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll, ready},
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use vnc::{PixelFormat, VncEncoding as E};

impl Options {
    pub(super) fn encodings(self) -> Vec<E> {
        let mut list = Vec::with_capacity(8);
        if self.copy_rect {
            list.push(E::CopyRect);
        }
        if self.encoding == Encoding::Tight && !self.low_color {
            list.push(E::Tight);
        }
        if self.encoding != Encoding::Raw {
            list.push(E::Zrle);
        }
        list.extend([E::Raw, E::ExtendedDesktopSizePseudo, E::DesktopSizePseudo]);
        if self.cursor != Cursor::Server && !self.low_color {
            list.push(E::CursorPseudo);
        }
        list
    }
    pub(super) fn pixels(self) -> PixelFormat {
        let mut pf = PixelFormat::rgba();
        if self.low_color {
            pf.bits_per_pixel = 8;
            pf.depth = 8;
            pf.red_max = 7;
            pf.green_max = 7;
            pf.blue_max = 3;
            pf.red_shift = 0;
            pf.green_shift = 3;
            pf.blue_shift = 6;
        }
        pf
    }
}
pub(super) struct Stream<T> {
    inner: T,
    expected: Vec<u8>,
    replacement: Vec<u8>,
    written: usize,
}
impl<T> Stream<T> {
    pub(super) fn new(inner: T, opts: Options, encodings: &[E]) -> Self {
        let mut expected = vec![2, 0, 0, encodings.len() as u8];
        for codec in encodings {
            expected.extend_from_slice(&(*codec as i32).to_be_bytes());
        }
        let mut replacement = expected.clone();
        if encodings.contains(&E::Tight) {
            // RFB compression levels -256..-247, JPEG quality levels -32..-23.
            for code in [
                opts.compression.map(|v| i32::from(v.min(9)) - 256),
                opts.jpeg.map(|v| i32::from(v.min(9)) - 32),
            ]
            .into_iter()
            .flatten()
            {
                replacement[3] += 1;
                replacement.extend_from_slice(&code.to_be_bytes());
            }
        }
        if expected == replacement {
            expected.clear();
        }
        Self {
            inner,
            expected,
            replacement,
            written: 0,
        }
    }
}
impl<T: AsyncRead + Unpin> AsyncRead for Stream<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl<T: AsyncWrite + Unpin> AsyncWrite for Stream<T> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if this.expected.is_empty() || buf != this.expected {
            return Pin::new(&mut this.inner).poll_write(cx, buf);
        }
        while this.written < this.replacement.len() {
            let n = ready!(
                Pin::new(&mut this.inner).poll_write(cx, &this.replacement[this.written..])
            )?;
            if n == 0 {
                return Poll::Ready(Err(io::ErrorKind::WriteZero.into()));
            }
            this.written += n;
        }
        this.expected.clear();
        Poll::Ready(Ok(buf.len()))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quality_and_compression_are_negotiated_only_for_tight() -> io::Result<()> {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut opts = Options {
            compression: Some(2),
            jpeg: Some(7),
            ..Options::default()
        };
        let (socket, mut peer) = tokio::io::duplex(3);
        let mut stream = Stream::new(socket, opts, &opts.encodings());
        let packet = stream.expected.clone();
        let mut actual = vec![0; packet.len() * 2 + 8];
        tokio::runtime::Builder::new_current_thread()
            .build()?
            .block_on(async {
                tokio::try_join!(
                    async {
                        stream.write_all(&packet).await?;
                        stream.write_all(&packet).await
                    },
                    peer.read_exact(&mut actual)
                )
            })?;
        assert_eq!(actual[3], packet[3] + 2);
        assert_eq!(
            &actual[packet.len()..packet.len() + 8],
            &[255, 255, 255, 2, 255, 255, 255, 231]
        );
        assert_eq!(&actual[packet.len() + 8..], packet);
        opts.low_color = true;
        opts.copy_rect = false;
        assert_eq!(opts.pixels().bits_per_pixel, 8);
        assert_eq!(
            opts.encodings(),
            [
                E::Zrle,
                E::Raw,
                E::ExtendedDesktopSizePseudo,
                E::DesktopSizePseudo
            ]
        );
        Ok(())
    }
}
