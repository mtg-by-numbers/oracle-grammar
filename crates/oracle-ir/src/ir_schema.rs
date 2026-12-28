//! The IR's shape, read from its Rust source, for tools that walk serialized cards
#[cfg(test)]
mod contract;

mod parse;
mod wire;
pub use wire::{Fields, Schema, Ty, TypeDef};

macro_rules! generated_file {
    ($name:literal) => {
        include_str!(concat!(env!("OUT_DIR"), "/generated-schema/", $name))
    };
}

macro_rules! frozen_file {
    ($name:literal) => {
        include_str!(concat!(env!("OUT_DIR"), "/frozen-schema/", $name))
    };
}

/// Descriptor for the legacy movement notation accepted by the grammar author.
pub fn frozen_authoring_json() -> &'static str {
    frozen_file!("185.json")
}

/// Descriptor for the current IR, independent of historical migration data.
pub fn frozen_current_json() -> &'static str {
    frozen_file!("249.json")
}

/// Current descriptor with whitespace trimmed for compiled runtimes.
pub fn frozen_current_compact_json() -> &'static str {
    frozen_file!("current.compact.json")
}

/// SHA-256 of the current immutable wire descriptor.
pub fn frozen_current_sha256() -> &'static str {
    frozen_file!("current.sha256")
}

/// Immutable historical wire descriptors used by portable migration tooling.
/// Unknown epochs return `None`; callers must not substitute the current schema.
pub fn frozen_json(version: u32) -> Option<&'static str> {
    Some(match version {
        180 => frozen_file!("180.json"),
        181 => frozen_file!("181.json"),
        182 => frozen_file!("182.json"),
        183 => frozen_file!("183.json"),
        184 => frozen_file!("184.json"),
        185 => frozen_authoring_json(),
        186 => frozen_file!("186.json"),
        187 => frozen_file!("187.json"),
        188 => frozen_file!("188.json"),
        189 => frozen_file!("189.json"),
        190 => frozen_file!("190.json"),
        191 => frozen_file!("191.json"),
        192 => frozen_file!("192.json"),
        193 => frozen_file!("193.json"),
        194 => frozen_file!("194.json"),
        195 => frozen_file!("195.json"),
        196 => frozen_file!("196.json"),
        197 => frozen_file!("197.json"),
        198 => frozen_file!("198.json"),
        199 => frozen_file!("199.json"),
        200 => frozen_file!("200.json"),
        201 => frozen_file!("201.json"),
        202 => frozen_file!("202.json"),
        203 => frozen_file!("203.json"),
        204 => frozen_file!("204.json"),
        205 => frozen_file!("205.json"),
        206 => frozen_file!("206.json"),
        207 => frozen_file!("207.json"),
        208 => frozen_file!("208.json"),
        209 => frozen_file!("209.json"),
        210 => frozen_file!("210.json"),
        211 => frozen_file!("211.json"),
        212 => frozen_file!("212.json"),
        213 => frozen_file!("213.json"),
        214 => frozen_file!("214.json"),
        215 => frozen_file!("215.json"),
        216 => frozen_file!("216.json"),
        217 => frozen_file!("217.json"),
        218 => frozen_file!("218.json"),
        219 => frozen_file!("219.json"),
        220 => frozen_file!("220.json"),
        221 => frozen_file!("221.json"),
        222 => frozen_file!("222.json"),
        223 => frozen_file!("223.json"),
        224 => frozen_file!("224.json"),
        225 => frozen_file!("225.json"),
        226 => frozen_file!("226.json"),
        227 => frozen_file!("227.json"),
        228 => frozen_file!("228.json"),
        229 => frozen_file!("229.json"),
        230 => frozen_file!("230.json"),
        231 => frozen_file!("231.json"),
        232 => frozen_file!("232.json"),
        233 => frozen_file!("233.json"),
        234 => frozen_file!("234.json"),
        235 => frozen_file!("235.json"),
        236 => frozen_file!("236.json"),
        237 => frozen_file!("237.json"),
        238 => frozen_file!("238.json"),
        239 => frozen_file!("239.json"),
        240 => frozen_file!("240.json"),
        241 => frozen_file!("241.json"),
        242 => frozen_file!("242.json"),
        243 => frozen_file!("243.json"),
        244 => frozen_file!("244.json"),
        245 => frozen_file!("245.json"),
        246 => frozen_file!("246.json"),
        247 => frozen_file!("247.json"),
        248 => frozen_file!("248.json"),
        249 => frozen_current_json(),
        _ => return None,
    })
}

/// Frozen signatures retained for contract verification.
pub fn frozen_signature(version: u32) -> Option<&'static str> {
    Some(match version {
        177 => frozen_file!("177.txt"),
        178 => frozen_file!("178.txt"),
        179 => frozen_file!("179.txt"),
        180 => frozen_file!("180.txt"),
        181 => frozen_file!("181.txt"),
        182 => frozen_file!("182.txt"),
        183 => frozen_file!("183.txt"),
        184 => frozen_file!("184.txt"),
        185 => frozen_file!("185.txt"),
        186 => frozen_file!("186.txt"),
        187 => frozen_file!("187.txt"),
        188 => frozen_file!("188.txt"),
        189 => frozen_file!("189.txt"),
        190 => frozen_file!("190.txt"),
        191 => frozen_file!("191.txt"),
        192 => frozen_file!("192.txt"),
        193 => frozen_file!("193.txt"),
        194 => frozen_file!("194.txt"),
        195 => frozen_file!("195.txt"),
        196 => frozen_file!("196.txt"),
        197 => frozen_file!("197.txt"),
        198 => frozen_file!("198.txt"),
        199 => frozen_file!("199.txt"),
        200 => frozen_file!("200.txt"),
        201 => frozen_file!("201.txt"),
        202 => frozen_file!("202.txt"),
        203 => frozen_file!("203.txt"),
        204 => frozen_file!("204.txt"),
        205 => frozen_file!("205.txt"),
        206 => frozen_file!("206.txt"),
        207 => frozen_file!("207.txt"),
        208 => frozen_file!("208.txt"),
        209 => frozen_file!("209.txt"),
        210 => frozen_file!("210.txt"),
        211 => frozen_file!("211.txt"),
        212 => frozen_file!("212.txt"),
        213 => frozen_file!("213.txt"),
        214 => frozen_file!("214.txt"),
        215 => frozen_file!("215.txt"),
        216 => frozen_file!("216.txt"),
        217 => frozen_file!("217.txt"),
        218 => frozen_file!("218.txt"),
        219 => frozen_file!("219.txt"),
        220 => frozen_file!("220.txt"),
        221 => frozen_file!("221.txt"),
        222 => frozen_file!("222.txt"),
        223 => frozen_file!("223.txt"),
        224 => frozen_file!("224.txt"),
        225 => frozen_file!("225.txt"),
        226 => frozen_file!("226.txt"),
        227 => frozen_file!("227.txt"),
        228 => frozen_file!("228.txt"),
        229 => frozen_file!("229.txt"),
        230 => frozen_file!("230.txt"),
        231 => frozen_file!("231.txt"),
        232 => frozen_file!("232.txt"),
        233 => frozen_file!("233.txt"),
        234 => frozen_file!("234.txt"),
        235 => frozen_file!("235.txt"),
        236 => frozen_file!("236.txt"),
        237 => frozen_file!("237.txt"),
        238 => frozen_file!("238.txt"),
        239 => frozen_file!("239.txt"),
        240 => frozen_file!("240.txt"),
        241 => frozen_file!("241.txt"),
        242 => frozen_file!("242.txt"),
        243 => frozen_file!("243.txt"),
        244 => frozen_file!("244.txt"),
        245 => frozen_file!("245.txt"),
        246 => frozen_file!("246.txt"),
        247 => frozen_file!("247.txt"),
        248 => frozen_file!("248.txt"),
        249 => frozen_file!("249.txt"),
        _ => return None,
    })
}

impl Schema {
    /// The table for this crate's own IR source, read when the crate was built.
    pub fn of_ir() -> Result<Self, String> {
        Self::generated(generated_file!("current.json"))
    }

    /// The IR with the source vocabulary and authoring helpers, each enum variant under
    /// its Serde constructor name, as compact authoring code writes it.
    pub fn authoring() -> Result<Self, String> {
        Self::generated(generated_file!("authoring.json"))
    }

    /// The external card vocabulary enums.
    pub fn source_vocabulary() -> Result<Self, String> {
        Self::generated(generated_file!("source-vocabulary.json"))
    }

    fn generated(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }

    /// Read a table from other Rust declarations.
    pub fn from_sources(sources: &[&str]) -> Result<Self, String> {
        parse::from_sources(sources)
    }

    /// Name each enum variant by its Serde constructor in these declarations.
    pub fn name_serde_variants(&mut self, sources: &[&str]) -> Result<(), String> {
        parse::serde_variant_names(self, sources)
    }

    pub fn variant(&self, ty: &str, name: &str) -> Option<(bool, &Fields)> {
        match self.types.get(ty)? {
            TypeDef::Enum { adjacent, variants } => variants
                .iter()
                .find(|(variant, _)| variant == name)
                .map(|(_, fields)| (*adjacent, fields)),
            TypeDef::Struct(_) => None,
        }
    }
}
