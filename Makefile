.PHONY: tting

# 가장 새 릴리스를 /Applications/tting-task-manager.app 에 설치하고 옛 tting-task-manager.app 을 지운다 (macOS Apple Silicon)
tting:
	bash apps/scripts/install-latest.sh
