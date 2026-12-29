//! Asking a host for Keela itself, and not for a program.

use std::io::{self, Read};
use std::time::{Duration, Instant};

use ureq::http::Method;
use ureq::http::header::CONTENT_LENGTH;

use super::{Request, message_for, parsed, proxy_for, send, target_of};

/// A way to ask hosts. The tests have one of their own, so none of them needs a network.
pub trait Reach {
    /// Asks for one address, and follows it nowhere else.
    ///
    /// # Errors
    ///
    /// Fails with the reason for people when nobody answers within that time.
    fn get(&self, address: &str, most: Duration) -> Result<Answer, String>;
}

/// What a host says.
pub struct Answer {
    pub status: u16,
    /// The whole address where it sends whoever asks.
    pub leads_to: Option<String>,
    /// How many bytes it says that there are.
    pub length: Option<u64>,
    /// Its errors are for people.
    pub body: Box<dyn Read>,
}

/// The network, over the proxy that this computer has.
#[derive(Debug, Clone, Copy)]
pub struct Web;

impl Reach for Web {
    fn get(&self, address: &str, most: Duration) -> Result<Answer, String> {
        let (address, site) =
            parsed(address).ok_or_else(|| "an address cannot be used".to_owned())?;

        let through =
            proxy_for(&address, true).map_err(|why| format!("cannot ask `{site}`: {why}"))?;

        let request = Request {
            method: Method::GET,
            address: address.clone(),
            site: site.clone(),
            headers: ureq::http::HeaderMap::new(),
            body: String::new(),
            charges: Vec::new(),
        };

        let answer = send(&request, true, through.as_ref(), Instant::now() + most);

        let failed = move |error: &ureq::Error| message_for(error, &site, through.as_ref(), None);
        let answer = answer.map_err(|error| failed(&error))?;

        let length = answer.headers().get(CONTENT_LENGTH);
        let length = length.and_then(|length| length.to_str().ok()?.parse().ok());

        Ok(Answer {
            status: answer.status().as_u16(),
            leads_to: target_of(&answer).map(|target| super::joined(&address, &target)),
            length,

            body: Box::new(Body {
                reader: answer.into_body().into_reader(),
                failed: Box::new(failed),
            }),
        })
    }
}

/// Says in its errors which host it was.
struct Body {
    reader: ureq::BodyReader<'static>,
    failed: Box<dyn Fn(&ureq::Error) -> String>,
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reader
            .read(buffer)
            .map_err(|error| io::Error::other((self.failed)(&ureq::Error::from(error))))
    }
}
