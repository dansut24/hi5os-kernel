# Build 126 — VMware Intel 82545EM Ethernet compatibility

Builds 124 and 125 fully green. User's VMware NAT VMX already uses e1000; serial log repeatedly reports NETWORK_PCI_ID=0x00000000100f8086. Build 125 only admitted 8086:100E in discovery, driver open and desktop VMware automatic connection, so this is a confirmed device selection blocker.

Add Intel 82545EM 8086:100F to the existing legacy E1000 driver and desktop auto-connect logic, preserving 82540EM 8086:100E. Validate memory BAR (32-bit or low 64-bit, aligned, below 4 GiB), PCI class, MAC validity; prefer RAR0 on 82545EM with pre-reset fallback and bounded EEPROM fallback. Report selected PCI ID and MMIO base, distinguish unsupported from initialisation failure. No E1000E or VMXNET3 support implied. No VMX, data disk, production service or browser API changes required.

Add mandatory QEMU e1000-82545em guest download and isolated alternate-subnet DHCP/DNS/routed HTTP gates using the same device ID as VMware. Existing 82540EM tests remain. QEMU model qualification is not VMware Workstation qualification; manual VMware link, DHCP, DNS and HTTPS still required. Keep existing VMX e1000 NAT, connect at power on, and use system-only upgrade package.
