# System recoverability

The operating system is a replaceable working environment. Important data is stored independently of the local installation, and complete system reconstruction is performed through reinstallation.

Local recoverability mechanisms facilitate system maintenance, configuration tracking and reversible experimentation.

## 1. Installation checklist

### Issue

Establish a consistent recoverability baseline before introducing purpose-specific functionality.

### Resolution

#### Filesystem architecture

- [ ] Configure Btrfs as the root filesystem.
- [ ] Configure a separate `/boot` partition.
- [ ] Configure swap as a separate partition or dedicated subvolume.
- [ ] Determine independent subvolume boundaries.
- [ ] Ensure the root subvolume architecture supports the intended rollback procedure.

#### Recoverability utilities

```bash
sudo apt install btrfs-progs etckeeper snapper
```

- [ ] Verify Etckeeper initialisation using the default configuration.
- [ ] Initialise Snapper for the root filesystem.

```bash
sudo snapper -c root create-config /
```

- [ ] Configure additional Snapper configurations where applicable.

#### Snapper retention policy

Configure `/etc/snapper/configs/root` to provide time-slider-style historical recovery points.

```ini
TIMELINE_CREATE="yes"
TIMELINE_CLEANUP="yes"
TIMELINE_LIMIT_HOURLY="4"
TIMELINE_LIMIT_DAILY="7"
TIMELINE_LIMIT_WEEKLY="4"
TIMELINE_LIMIT_MONTHLY="6"
TIMELINE_LIMIT_YEARLY="0"
```

- [ ] Configure number-based snapshot cleanup.
- [ ] Configure independently retained yearly snapshots.

`/etc/systemd/system/snapper-yearly.service`

```ini
[Unit]
Description=Create yearly Snapper snapshot for /
Documentation=man:snapper(8)

[Service]
Type=oneshot
ExecStart=/bin/sh -c \
  '/usr/bin/snapper -c root create --description "yearly-$(date +%%Y)" --userdata important=yes'
```

`/etc/systemd/system/snapper-yearly.timer`

```ini
[Unit]
Description=Yearly Snapper snapshot for /

[Timer]
OnCalendar=yearly
Persistent=true

[Install]
WantedBy=timers.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now snapper-yearly.timer
```

Yearly snapshots are retained independently of automatic cleanup algorithms.

#### Initial upgrade and rollback

- [ ] Create an identifiable baseline snapshot.

```bash
sudo snapper -c root create \
  --description "Initial installation baseline"
```

- [ ] Perform a full system upgrade.

```bash
sudo apt update && sudo apt full-upgrade -y
```

- [ ] Execute the rollback checklist below.
- [ ] Repeat the full system upgrade after successful rollback.

## 2. Rollback checklist

### Issue

Restore an operational system following undesirable system changes.

### Resolution

- [ ] Identify the desired recovery point.

```bash
sudo snapper -c root list
```

- [ ] Perform root filesystem rollback.

```bash
sudo snapper -c root rollback <snapshot-number>
```

- [ ] Ensure the boot configuration selects the restored root subvolume.
- [ ] Ensure kernel and initramfs consistency.
- [ ] Reboot.
- [ ] Verify restoration of the intended system state.
- [ ] Verify independently managed subvolumes remain unaffected.
- [ ] Verify continued operation of Snapper and Etckeeper.

If the installed system is inaccessible, use bootable installation media to access the filesystem, restore the root subvolume and repair the boot environment as necessary.

## Pending validation

- Rollback-compatible root subvolume architecture.
- Number-based snapshot cleanup policy.
- Root subvolume activation following Snapper rollback.
- Kernel and boot environment recovery procedure.
