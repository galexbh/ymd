//! The sums of the tools whose authors publish none. GitHub works out the one of every file that was
//! uploaded since June 2025, so a new version of them brings its own. Their last ones are older, and
//! ymd knows those byte for byte.

/// A release that ymd knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub tag: &'static str,
    /// The archive of this system.
    pub asset: &'static str,
    /// Its SHA-256, in lowercase hex.
    pub sha256: &'static str,
    /// The one of the program inside, which is what stays in the tools folder.
    pub program: &'static str,
}

impl Known {
    /// The sum of `asset` in the release `tag`, if it is the one that ymd knows.
    pub fn sum_of(&self, tag: &str, asset: &str) -> Option<&'static str> {
        (self.tag == tag && self.asset == asset).then_some(self.sha256)
    }
}

/// The same that Scoop and winget have.
pub const ARIA2_WINDOWS: Known = Known {
    tag: "release-1.37.0",
    asset: "aria2-1.37.0-win-64bit-build1.zip",
    sha256: "67d015301eef0b612191212d564c5bb0a14b5b9c4796b76454276a4d28d9b288",
    program: "be2099c214f63a3cb4954b09a0becd6e2e34660b886d4c898d260febfe9d70c2",
};

const ATOMICPARSLEY: &str = "20240608.083822.1ed9031";

/// The same that Scoop has.
pub const ATOMICPARSLEY_WINDOWS: Known = Known {
    tag: ATOMICPARSLEY,
    asset: "AtomicParsleyWindows.zip",
    sha256: "cc7c5a7dcaba28869f3819e4a57f382dc0ff307b7b013f9bffd028605ae6f52d",
    program: "f571d68e448b80607081f6742a34ab00ba10abd21d4b894b400b6415d8413db1",
};

pub const ATOMICPARSLEY_MACOS: Known = Known {
    tag: ATOMICPARSLEY,
    asset: "AtomicParsleyMacOS.zip",
    sha256: "48d5d977c6d0b4be64f0a065da698cdc2e7ac31d6d195e9ced3b2bd6194a1e9f",
    program: "b078c0dde1b4c1d07c9fbb1598dc3680b6515bebae80797f10ac846c6924f25f",
};

pub const ATOMICPARSLEY_LINUX: Known = Known {
    tag: ATOMICPARSLEY,
    asset: "AtomicParsleyLinux.zip",
    sha256: "3ad238d57845fafa27563046478e78552f3cc61eabd8c308f2dc007a9c3c40b7",
    program: "1108d5c5815a4c5c25cb5a82ff578cf7d74200b894eb53d3b2236416fe30c43a",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_file_has_the_sum() {
        let known = ATOMICPARSLEY_LINUX;
        assert_eq!(known.sum_of(known.tag, known.asset), Some(known.sha256));
        // The name does not change between versions, and what is inside does.
        assert_eq!(known.sum_of("20270101.000000.abcdef0", known.asset), None);
        assert_eq!(known.sum_of(known.tag, "AtomicParsleyMacOS.zip"), None);
    }
}
