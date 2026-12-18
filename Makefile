.PHONY: tting

# 가장 새 릴리스를 /Applications/ttingOS.app 에 설치하고 옛 tting-os.app 을 지운다 (macOS Apple Silicon)
tting:
	bash apps/scripts/install-latest.sh
