ARCH := x86_64
TARGET := x86_64-unknown-none
KERNEL_BIN := target/$(TARGET)/release/kernel
ISO_DIR := build/iso_root
ISO_FILE := build/xenithra-os.iso
LIMINE_DIR := build/limine
OVMF_CODE ?= /usr/share/OVMF/OVMF_CODE.fd

QEMU_COMMON := -M q35 -m 512M -smp 2 \
	-serial stdio \
	-device virtio-vga,xres=1280,yres=800 \
	-device i8042 \
	-no-reboot -no-shutdown

.PHONY: all build iso vbox run run-uefi run-vga clean limine

all: iso

vbox: iso
	python3 scripts/make_vbox.py

build:
	cargo build --release --package kernel

limine:
	@if [ ! -d "$(LIMINE_DIR)" ]; then \
		git clone https://github.com/limine-bootloader/limine.git --branch=v8.x-binary --depth=1 $(LIMINE_DIR); \
		$(MAKE) -C $(LIMINE_DIR); \
	fi

iso: build limine
	rm -rf $(ISO_DIR)
	mkdir -p $(ISO_DIR)/boot/limine $(ISO_DIR)/EFI/BOOT $(ISO_DIR)/ui $(ISO_DIR)/runtime
	cp $(KERNEL_BIN) $(ISO_DIR)/boot/kernel.elf
	cp limine.conf $(ISO_DIR)/boot/limine/limine.conf
	if [ -d "desktop-prism-ui/dist" ]; then cp -r desktop-prism-ui/dist/* $(ISO_DIR)/ui/; fi
	if [ -f "build/assets/wallpaper.raw" ]; then cp build/assets/wallpaper.raw $(ISO_DIR)/ui/wallpaper.raw; fi
	cp scripts/bridge_server.mjs $(ISO_DIR)/runtime/
	cp desktop-prism-ui/electron/main.cjs $(ISO_DIR)/runtime/
	cp desktop-prism-ui/package.json $(ISO_DIR)/runtime/
	cp $(LIMINE_DIR)/limine-bios.sys $(ISO_DIR)/boot/limine/
	cp $(LIMINE_DIR)/limine-bios-cd.bin $(ISO_DIR)/boot/limine/
	cp $(LIMINE_DIR)/limine-uefi-cd.bin $(ISO_DIR)/boot/limine/
	cp $(LIMINE_DIR)/BOOTX64.EFI $(ISO_DIR)/EFI/BOOT/
	xorriso -as mkisofs -R -r -J -b boot/limine/limine-bios-cd.bin \
		-no-emul-boot -boot-load-size 4 -boot-info-table -hfsplus \
		-apm-block-size 2048 --efi-boot boot/limine/limine-uefi-cd.bin \
		-efi-boot-part --efi-boot-image --protective-msdos-label \
		$(ISO_DIR) -o $(ISO_FILE)
	$(LIMINE_DIR)/limine bios-install $(ISO_FILE)

run: iso
	qemu-system-x86_64 $(QEMU_COMMON) -cdrom $(ISO_FILE)

run-vga: iso
	qemu-system-x86_64 -M q35 -m 512M -smp 2 -serial stdio -vga std -cdrom $(ISO_FILE)

run-uefi: iso
	qemu-system-x86_64 $(QEMU_COMMON) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_CODE) \
		-cdrom $(ISO_FILE)

clean:
	cargo clean
	rm -rf build
