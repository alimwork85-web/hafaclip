import './panelBridge'
import { createRoot } from 'react-dom/client'
import App from './App'
import { blockBrowserBehavior } from './browserKeys'
import './fonts.css'
import './styles.css'

blockBrowserBehavior()
createRoot(document.getElementById('root')).render(<App />)
