//! Where a folder is: on this computer or on a server.

use std::fmt;
use std::path::{Path, PathBuf};

/// Where a folder is. "/srv" on a server and "/srv" here are two folders, so
/// nothing takes the path out of a location without a look at which of them it is:
/// [`Location::here`] and [`Location::local`] have none for a folder on a server.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Location {
    /// On this computer. An empty path leads nowhere, and one of [`Location::of_tag`]
    /// to the files with a tag, which are in many folders here.
    Here(String),
    /// On a server, with `/` between the names, whatever system this one has.
    There { server: Server, path: String },
}

/// A server and who logs in there. It holds no password.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Server {
    pub protocol: Protocol,
    pub user: String,
    /// A name or an address. One of IPv6 has no brackets here.
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Protocol {
    Sftp,
    Ftps,
    Ftp,
}

/// What the path starts with that lists all files with a tag. No folder has such
/// a path, as those of folders are whole.
const TAG: &str = "tag:";

/// The location of what has none.
pub(crate) static NOWHERE: Location = Location::Here(String::new());

impl Location {
    /// The list of all files with this tag.
    pub(crate) fn of_tag(tag: &str) -> Location {
        Location::Here(format!("{TAG}{tag}"))
    }

    /// The tag whose files are listed there, if it is no folder.
    pub(crate) fn tag(&self) -> Option<&str> {
        self.here()?.strip_prefix(TAG)
    }

    /// The path, if it is on this computer.
    pub fn here(&self) -> Option<&str> {
        match self {
            Location::Here(path) => Some(path),
            Location::There { .. } => None,
        }
    }

    /// The path to work with, if it is a folder or a file on this computer. There is
    /// no other way from a location to a file.
    pub fn local(&self) -> Option<PathBuf> {
        let path = self.here().filter(|_| self.tag().is_none());
        path.map(PathBuf::from)
    }

    pub(crate) fn is_nowhere(&self) -> bool {
        self.here() == Some("")
    }

    /// The folder with this name in this one.
    pub(crate) fn join(&self, name: &str) -> Location {
        match self {
            Location::Here(path) => Path::new(path).join(name).into(),
            Location::There { server, path } => Location::There {
                server: server.clone(),
                path: format!("{}/{name}", path.trim_end_matches('/')),
            },
        }
    }

    /// The folder that this one is in.
    pub(crate) fn above(&self) -> Option<Location> {
        match self {
            Location::Here(path) => Some(Path::new(path).parent()?.into()),
            Location::There { server, path } => {
                let (above, name) = path.trim_end_matches('/').rsplit_once('/')?;
                let root = if above.is_empty() { "/" } else { above };
                (!name.is_empty()).then(|| Location::There {
                    server: server.clone(),
                    path: root.into(),
                })
            }
        }
    }

    /// The last name of it, or all of it where there is none.
    pub(crate) fn name(&self) -> String {
        let name = match self {
            Location::Here(path) => {
                let name = Path::new(path).file_name();
                name.map(|name| name.to_string_lossy().into())
            }
            Location::There { path, .. } => {
                let names = path.split('/').rfind(|name| !name.is_empty());
                names.map(String::from)
            }
        };
        name.unwrap_or_else(|| self.to_string())
    }

    /// Whether it is the same folder, in whatever way the system lets the path be written.
    pub(crate) fn is_same(&self, other: &Location) -> bool {
        match (self, other) {
            (Location::Here(own), Location::Here(other)) => Path::new(own) == Path::new(other),
            _ => self == other,
        }
    }

    /// The name in this folder that leads to the one `below` it.
    pub(crate) fn toward(&self, below: &Location) -> Option<String> {
        match (self, below) {
            (Location::Here(above), Location::Here(below)) => {
                let below = Path::new(below).strip_prefix(above).ok()?;
                Some(below.iter().next()?.to_str()?.to_string())
            }
            (
                Location::There { server, path },
                Location::There {
                    server: other,
                    path: below,
                },
            ) if server == other => {
                let below = below.strip_prefix(path.trim_end_matches('/'))?;
                let name = below.strip_prefix('/')?.split('/').next()?;
                (!name.is_empty()).then(|| name.into())
            }
            _ => None,
        }
    }
}

impl Default for Location {
    fn default() -> Location {
        NOWHERE.clone()
    }
}

/// A path is one of this computer, unless it is said to be another.
impl From<&str> for Location {
    fn from(path: &str) -> Location {
        Location::Here(path.into())
    }
}

impl From<String> for Location {
    fn from(path: String) -> Location {
        Location::Here(path)
    }
}

impl From<&Path> for Location {
    fn from(path: &Path) -> Location {
        Location::Here(path.to_string_lossy().into())
    }
}

impl From<PathBuf> for Location {
    fn from(path: PathBuf) -> Location {
        path.as_path().into()
    }
}

/// What a person reads: the path, or the address of the server with it.
impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Location::Here(path) => f.write_str(path),
            Location::There { server, path } => write!(f, "{server}{}", encoded(path, "/")),
        }
    }
}

impl Protocol {
    pub(crate) fn port(self) -> u16 {
        match self {
            Protocol::Sftp => 22,
            Protocol::Ftps | Protocol::Ftp => 21,
        }
    }

    pub(crate) fn scheme(self) -> &'static str {
        match self {
            Protocol::Sftp => "sftp",
            Protocol::Ftps => "ftps",
            Protocol::Ftp => "ftp",
        }
    }
}

/// The address, as `sftp://me@host:2222`. The usual port is left out.
impl fmt::Display for Server {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}://", self.protocol.scheme())?;
        if !self.user.is_empty() {
            write!(f, "{}@", encoded(&self.user, ""))?;
        }
        if self.host.contains(':') {
            write!(f, "[{}]", self.host)?;
        } else {
            f.write_str(&self.host)?;
        }
        if self.port != self.protocol.port() {
            write!(f, ":{}", self.port)?;
        }
        Ok(())
    }
}

/// `text` as it stands in an address, where some characters have a meaning. The
/// letters of all languages stay, and so do the characters in `free`.
fn encoded(text: &str, free: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() || "-._~ ".contains(c) || free.contains(c) {
            out.push(c);
        } else {
            let mut bytes = [0; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() {
                out += &format!("%{byte:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder on a server that has the same path as one here may have.
    pub(crate) fn far(path: &str) -> Location {
        Location::There {
            server: Server {
                protocol: Protocol::Sftp,
                user: "me".into(),
                host: "box".into(),
                port: 22,
            },
            path: path.into(),
        }
    }

    #[test]
    fn a_folder_on_a_server_has_no_path_here() {
        let (here, there) = (Location::from("/srv"), far("/srv"));
        assert_eq!((here.here(), there.here()), (Some("/srv"), None));
        assert_eq!((here.local(), there.local()), (Some("/srv".into()), None));
        assert_ne!(here, there);
        assert_eq!(there.join("a").local(), None);
        assert!(Location::default().is_nowhere() && !here.is_nowhere() && !there.is_nowhere());
        // What a person reads is no path that anything can be done with either.
        let shown = Location::from(there.to_string());
        assert!(shown.local().is_some_and(|path| !path.is_absolute()));
    }

    #[test]
    fn the_list_of_a_tag_is_no_folder_to_work_in() {
        let red = Location::of_tag("Red");
        assert_eq!((red.tag(), red.local()), (Some("Red"), None));
        // What is saved and read again is the same list.
        assert_eq!(red.here().map(Location::from), Some(red));
        for folder in [
            "/home/tag:Red".into(),
            far("/tag:Red"),
            far("tag:Red"),
            Location::default(),
        ] {
            assert_eq!(folder.tag(), None, "{folder}");
        }
    }

    #[test]
    fn a_name_joined_to_a_server_folder_has_one_slash_before_it() {
        assert_eq!(far("/").join("srv"), far("/srv"));
        assert_eq!(far("/srv").join("a b"), far("/srv/a b"));
    }

    #[test]
    fn the_way_down_is_known_only_in_the_same_place() {
        assert_eq!(far("/").toward(&far("/srv/www")).as_deref(), Some("srv"));
        assert_eq!(far("/srv").toward(&far("/srv/www")).as_deref(), Some("www"));
        for (above, below) in [
            (far("/srv"), far("/srv")),
            (far("/srv"), far("/srv2/www")),
            (far("/srv/www"), far("/srv")),
            (far("/srv"), "/srv/www".into()),
            ("/srv".into(), far("/srv/www")),
        ] {
            assert_eq!(above.toward(&below), None, "{above} {below}");
        }
        assert_eq!(
            Location::from("/srv")
                .toward(&"/srv/www/a".into())
                .as_deref(),
            Some("www")
        );
    }

    #[test]
    fn a_folder_has_a_name_and_one_above_it() {
        for (folder, name, above) in [
            (far("/srv/a b"), "a b", Some(far("/srv"))),
            (far("/srv/"), "srv", Some(far("/"))),
            (far("/"), "sftp://me@box/", None),
            ("/srv/www".into(), "www", Some("/srv".into())),
            ("/".into(), "/", None),
        ] {
            assert_eq!((folder.name(), folder.above()), (name.into(), above));
        }
    }

    #[test]
    fn an_address_is_written_without_what_goes_without_saying() {
        let server = |protocol, user: &str, host: &str, port| Server {
            protocol,
            user: user.into(),
            host: host.into(),
            port,
        };
        for (server, address) in [
            (server(Protocol::Sftp, "me", "box", 22), "sftp://me@box"),
            (server(Protocol::Sftp, "", "box", 2222), "sftp://box:2222"),
            (
                server(Protocol::Ftps, "a@b", "::1", 21),
                "ftps://a%40b@[::1]",
            ),
            (server(Protocol::Ftp, "me", "::1", 22), "ftp://me@[::1]:22"),
        ] {
            assert_eq!(server.to_string(), address);
        }
        let odd = far("/a b/50%/ünï#1?");
        assert_eq!(odd.to_string(), "sftp://me@box/a b/50%25/ünï%231%3F");
    }
}
