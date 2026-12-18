// Offline import. Pin the receipt from channelaccept independently of the file.
import { readFileSync } from 'node:fs'
import { openArchive } from './growth.js'

try {
  const archive=JSON.parse(readFileSync(0,'utf8'))
  process.stdout.write(JSON.stringify(openArchive(archive,process.argv[2])))
}catch{
  process.stderr.write('Invalid signed channel archive or approval receipt\n')
  process.exitCode=1
}
