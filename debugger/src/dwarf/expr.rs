//! Single-op location expressions from LO reference §9.5.

use super::reader::Reader;
use crate::error::{Error, Result};
use crate::model::Location;

pub fn decode_location(ops: &[u8]) -> Result<Location> {
    let mut op = Reader::new(ops, "DW_AT_location");
    let location = match op.u8()? {
        0x91 => Location::FrameOffset(op.sleb()?),
        0x03 => Location::Static(op.u64()?),
        opcode => {
            return Err(Error::Unsupported(format!(
                "DW_AT_location opcode 0x{opcode:x}"
            )))
        }
    };
    if !op.is_empty() {
        return Err(Error::Unsupported(
            "multiple DW_AT_location operations".into(),
        ));
    }
    Ok(location)
}

pub fn check_frame_base(ops: &[u8]) -> Result<()> {
    if ops == [0x9c] {
        Ok(())
    } else {
        Err(Error::Unsupported(
            "DW_AT_frame_base must be DW_OP_call_frame_cfa".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_complete_single_op_expressions() {
        assert_eq!(
            decode_location(&[0x91, 0xb8, 0x7f]).unwrap(),
            Location::FrameOffset(-72)
        );
        assert_eq!(
            decode_location(&[3, 1, 2, 3, 4, 5, 6, 7, 8]).unwrap(),
            Location::Static(0x0807060504030201)
        );
        assert!(decode_location(&[0x76, 0]).is_err());
        assert!(decode_location(&[0x91, 0, 0x9c]).is_err());
        assert!(check_frame_base(&[0x9c]).is_ok());
        assert!(check_frame_base(&[0x9c, 0x9c]).is_err());
    }
}
