#!/usr/bin/env python3
"""Generate VirtualBox-ready .vdi (Fixed VDI 1.1) and .ova (OVF + streamOptimized VMDK)
from the hybrid Limine image build/xenithra-os.iso."""

import hashlib
import math
import os
import struct
import tarfile
import uuid
import zlib

ISO_PATH = "build/xenithra-os.iso"
VDI_PATH = "build/xenithra-os.vdi"
VMDK_PATH = "build/xenithra-os-disk001.vmdk"
OVF_PATH = "build/xenithra-os.ovf"
OVA_PATH = "build/xenithra-os.ova"

BLOCK_SIZE = 1024 * 1024  # 1 MiB VDI block
SECTOR_SIZE = 512


def align_up(val: int, align: int) -> int:
    return (val + align - 1) // align * align


def write_vdi(raw_data: bytes, out_path: str) -> None:
    num_blocks = max(1, math.ceil(len(raw_data) / BLOCK_SIZE))
    disk_size = num_blocks * BLOCK_SIZE
    padded_data = raw_data + b"\x00" * (disk_size - len(raw_data))

    offset_blocks = 4096
    block_map_size = num_blocks * 4
    offset_data = align_up(offset_blocks + block_map_size, 4096)

    hdr = bytearray(offset_blocks)
    banner = b"<<< Oracle VM VirtualBox Disk Image >>>\n"
    hdr[0 : len(banner)] = banner

    struct.pack_into("<III", hdr, 0x40, 0xBEDA107F, 0x00010001, 0x0190)
    struct.pack_into("<II", hdr, 0x4C, 2, 0)  # Type=2 (Fixed), Flags=0
    desc = b"XenithraOS x86_64 Bootable Disk\x00"
    hdr[0x54 : 0x54 + len(desc)] = desc

    struct.pack_into("<II", hdr, 0x154, offset_blocks, offset_data)
    struct.pack_into("<IIII", hdr, 0x15C, 0, 0, 0, SECTOR_SIZE)
    struct.pack_into("<I", hdr, 0x16C, 0)
    struct.pack_into("<Q", hdr, 0x170, disk_size)
    struct.pack_into("<IIII", hdr, 0x178, BLOCK_SIZE, 0, num_blocks, num_blocks)
    hdr[0x188:0x198] = uuid.uuid4().bytes
    struct.pack_into("<IIII", hdr, 0x1C8, 0, 0, 0, SECTOR_SIZE)

    block_map = struct.pack(f"<{num_blocks}I", *range(num_blocks))
    map_pad = b"\x00" * (offset_data - offset_blocks - len(block_map))

    with open(out_path, "wb") as f:
        f.write(hdr)
        f.write(block_map)
        f.write(map_pad)
        f.write(padded_data)


def write_stream_optimized_vmdk(raw_data: bytes, out_path: str) -> int:
    """Writes a VMDK streamOptimized sparse extent (grain = 128 sectors = 64 KiB)."""
    grain_sectors = 128
    grain_bytes = grain_sectors * SECTOR_SIZE
    num_sectors = align_up(len(raw_data), grain_bytes) // SECTOR_SIZE
    disk_size = num_sectors * SECTOR_SIZE
    padded = raw_data + b"\x00" * (disk_size - len(raw_data))

    num_grains = num_sectors // grain_sectors
    gt_entries_per_gt = 512
    num_gts = math.ceil(num_grains / gt_entries_per_gt)

    desc = (
        "# Disk DescriptorFile\n"
        "version=1\n"
        "encoding=\"UTF-8\"\n"
        "CID=fffffffe\n"
        "parentCID=ffffffff\n"
        "createType=\"streamOptimized\"\n\n"
        "# Extent description\n"
        f"RW {num_sectors} SPARSE \"xenithra-os-disk001.vmdk\"\n\n"
        "# The Disk Data Base\n"
        "ddb.virtualHWVersion = \"14\"\n"
        "ddb.adapterType = \"ide\"\n"
        f"ddb.geometry.cylinders = \"{max(1, num_sectors // (16 * 63))}\"\n"
        "ddb.geometry.heads = \"16\"\n"
        "ddb.geometry.sectors = \"63\"\n"
    ).encode("utf-8")

    desc_sectors = align_up(len(desc), SECTOR_SIZE) // SECTOR_SIZE
    desc_padded = desc + b"\x00" * (desc_sectors * SECTOR_SIZE - len(desc))

    # Layout:
    # Sector 0: SparseExtentHeader (512 bytes)
    # Sector 1..1+desc_sectors: Embedded Descriptor
    # Grains + Grain Tables + Grain Directory + Footer + EOS
    body = bytearray()
    cur_sector = 1 + desc_sectors

    def append_aligned(data: bytes) -> int:
        nonlocal cur_sector
        start = cur_sector
        rem = len(data) % SECTOR_SIZE
        pad = (SECTOR_SIZE - rem) if rem else 0
        body.extend(data)
        if pad:
            body.extend(b"\x00" * pad)
        cur_sector += (len(data) + pad) // SECTOR_SIZE
        return start

    grain_lbas = []
    for g in range(num_grains):
        chunk = padded[g * grain_bytes : (g + 1) * grain_bytes]
        if chunk == b"\x00" * grain_bytes:
            grain_lbas.append(0)
            continue
        comp = zlib.compress(chunk, level=6)
        marker = struct.pack("<QI", g * grain_sectors, len(comp))
        lba = append_aligned(marker + comp)
        grain_lbas.append(lba)

    # Write Grain Tables (each 512 * 4 = 2048 bytes = 4 sectors)
    gd_entries = []
    for gt_idx in range(num_gts):
        slice_lbas = grain_lbas[gt_idx * gt_entries_per_gt : (gt_idx + 1) * gt_entries_per_gt]
        while len(slice_lbas) < gt_entries_per_gt:
            slice_lbas.append(0)
        gt_bytes = struct.pack(f"<{gt_entries_per_gt}I", *slice_lbas)
        gt_marker = struct.pack("<QII", gt_entries_per_gt * 4 // SECTOR_SIZE, 0, 2)  # MARKER_GT=2
        append_aligned(gt_marker)
        gt_lba = append_aligned(gt_bytes)
        gd_entries.append(gt_lba)

    # Grain Directory
    gd_bytes = struct.pack(f"<{len(gd_entries)}I", *gd_entries)
    gd_sectors = align_up(len(gd_bytes), SECTOR_SIZE) // SECTOR_SIZE
    gd_marker = struct.pack("<QII", gd_sectors, 0, 3)  # MARKER_GD=3
    append_aligned(gd_marker)
    gd_offset = append_aligned(gd_bytes)

    def make_header(gd_off: int) -> bytes:
        # SparseExtentHeader (512 bytes)
        # flags: bit 0 (valid new line), bit 16 (compressed), bit 17 (markers) = 0x30001
        h = bytearray(512)
        struct.pack_into(
            "<IIIQQQQIQQQB4sH",
            h,
            0,
            0x564D444B,  # 'KDMV'
            3,           # version 3 for streamOptimized
            0x00030001,  # flags
            num_sectors,
            grain_sectors,
            1,           # descriptorOffset
            desc_sectors,
            gt_entries_per_gt,
            0,           # rgdOffset
            gd_off,      # gdOffset
            1 + desc_sectors,  # overHead
            0,           # uncleanShutdown (B)
            b"\n \r\n",   # singleEndLineChar + nonEndLineChar + doubleEndLineChar (4s)
            1,           # compressAlgorithm = DEFLATE (H)
        )
        return bytes(h)

    # Footer marker + Footer + EOS marker
    footer_marker = struct.pack("<QII", 1, 0, 4)  # MARKER_FOOTER=4
    append_aligned(footer_marker)
    append_aligned(make_header(gd_offset))
    eos_marker = struct.pack("<QII", 0, 0, 0)  # MARKER_EOS=0
    append_aligned(eos_marker)

    with open(out_path, "wb") as f:
        # Header gdOffset = 0xFFFFFFFFFFFFFFFF for streamOptimized (footer holds real gdOffset)
        f.write(make_header(0xFFFFFFFFFFFFFFFF))
        f.write(desc_padded)
        f.write(body)

    return disk_size


def write_ovf(vmdk_size: int, disk_capacity: int, out_path: str) -> None:
    ovf = f"""<?xml version="1.0"?>
<Envelope ovf:version="1.0" xml:lang="en-US"
  xmlns="http://schemas.dmtf.org/ovf/envelope/1"
  xmlns:ovf="http://schemas.dmtf.org/ovf/envelope/1"
  xmlns:rasd="http://schemas.dmtf.org/wbem/wscim/1/cim-schema/2/CIM_ResourceAllocationSettingData"
  xmlns:vssd="http://schemas.dmtf.org/wbem/wscim/1/cim-schema/2/CIM_VirtualSystemSettingData"
  xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
  xmlns:vbox="http://www.virtualbox.org/ovf/machine">
  <References>
    <File ovf:href="xenithra-os-disk001.vmdk" ovf:id="file1" ovf:size="{vmdk_size}"/>
  </References>
  <DiskSection>
    <Info>Virtual disk information</Info>
    <Disk ovf:capacity="{disk_capacity}" ovf:capacityAllocationUnits="byte" ovf:diskId="vmdisk1" ovf:fileRef="file1" ovf:format="http://www.vmware.com/interfaces/specifications/vmdk.html#streamOptimized"/>
  </DiskSection>
  <VirtualSystem ovf:id="XenithraOS">
    <Info>XenithraOS x86_64</Info>
    <Name>XenithraOS</Name>
    <OperatingSystemSection ovf:id="102">
      <Info>Other 64-bit OS</Info>
      <Description>Other_64</Description>
    </OperatingSystemSection>
    <VirtualHardwareSection>
      <Info>Virtual hardware requirements</Info>
      <System>
        <vssd:ElementName>Virtual Hardware Family</vssd:ElementName>
        <vssd:InstanceID>0</vssd:InstanceID>
        <vssd:VirtualSystemIdentifier>XenithraOS</vssd:VirtualSystemIdentifier>
        <vssd:VirtualSystemType>virtualbox-2.2</vssd:VirtualSystemType>
      </System>
      <Item>
        <rasd:Caption>2 virtual CPU</rasd:Caption>
        <rasd:Description>Number of virtual CPUs</rasd:Description>
        <rasd:ElementName>2 virtual CPU</rasd:ElementName>
        <rasd:InstanceID>1</rasd:InstanceID>
        <rasd:ResourceType>3</rasd:ResourceType>
        <rasd:VirtualQuantity>2</rasd:VirtualQuantity>
      </Item>
      <Item>
        <rasd:AllocationUnits>MegaBytes</rasd:AllocationUnits>
        <rasd:Caption>512 MB of memory</rasd:Caption>
        <rasd:Description>Memory Size</rasd:Description>
        <rasd:ElementName>512 MB of memory</rasd:ElementName>
        <rasd:InstanceID>2</rasd:InstanceID>
        <rasd:ResourceType>4</rasd:ResourceType>
        <rasd:VirtualQuantity>512</rasd:VirtualQuantity>
      </Item>
      <Item>
        <rasd:Address>0</rasd:Address>
        <rasd:Caption>ideController0</rasd:Caption>
        <rasd:Description>IDE Controller</rasd:Description>
        <rasd:ElementName>ideController0</rasd:ElementName>
        <rasd:InstanceID>3</rasd:InstanceID>
        <rasd:ResourceSubType>PIIX4</rasd:ResourceSubType>
        <rasd:ResourceType>5</rasd:ResourceType>
      </Item>
      <Item>
        <rasd:AddressOnParent>0</rasd:AddressOnParent>
        <rasd:Caption>disk1</rasd:Caption>
        <rasd:Description>Disk Image</rasd:Description>
        <rasd:ElementName>disk1</rasd:ElementName>
        <rasd:HostResource>ovf:/disk/vmdisk1</rasd:HostResource>
        <rasd:InstanceID>4</rasd:InstanceID>
        <rasd:Parent>3</rasd:Parent>
        <rasd:ResourceType>17</rasd:ResourceType>
      </Item>
    </VirtualHardwareSection>
  </VirtualSystem>
</Envelope>
"""
    with open(out_path, "w", encoding="utf-8") as f:
        f.write(ovf)


def main() -> None:
    if not os.path.exists(ISO_PATH):
        raise SystemExit(f"Missing {ISO_PATH}; run `make iso` first.")
    with open(ISO_PATH, "rb") as f:
        raw_data = f.read()

    write_vdi(raw_data, VDI_PATH)
    disk_capacity = write_stream_optimized_vmdk(raw_data, VMDK_PATH)
    vmdk_size = os.path.getsize(VMDK_PATH)
    write_ovf(vmdk_size, disk_capacity, OVF_PATH)

    # Package OVF + VMDK into OVA (OVF must be first entry in ustar tar)
    with tarfile.open(OVA_PATH, "w", format=tarfile.USTAR_FORMAT) as tar:
        tar.add(OVF_PATH, arcname="xenithra-os.ovf")
        tar.add(VMDK_PATH, arcname="xenithra-os-disk001.vmdk")

    print(f"Generated {VDI_PATH} ({os.path.getsize(VDI_PATH)} bytes)")
    print(f"Generated {OVA_PATH} ({os.path.getsize(OVA_PATH)} bytes)")


if __name__ == "__main__":
    main()
